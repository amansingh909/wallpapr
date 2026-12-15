// Ported from anima src/render/we_effect.rs at 6162cad (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Rewrites that make Wallpaper Engine's loosely typed shader code valid
//! GLSL ES 3.00: integer and float coercions, vector width fixes, and
//! matching varyings and uniforms between the two stages.

use std::collections::HashMap;

/// Deepest recursion the rewrite passes allow. Past it a pass leaves its
/// input unchanged, so hostile nesting cannot exhaust the stack.
pub(crate) const MAX_RECURSION: usize = 200;

thread_local! {
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts one level of recursion while alive; `None` when too deep.
pub(crate) struct DepthGuard;

impl DepthGuard {
    pub(crate) fn enter() -> Option<DepthGuard> {
        DEPTH.with(|d| {
            if d.get() >= MAX_RECURSION {
                None
            } else {
                d.set(d.get() + 1);
                Some(DepthGuard)
            }
        })
    }
}

impl Drop for DepthGuard {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

pub(crate) fn is_ident_start(c: u8) -> bool {
    // ASCII only: shader sources can contain UTF-8 comments, and treating
    // continuation bytes as letters would cut a slice inside a character.
    c.is_ascii_alphabetic() || c == b'_'
}

pub(crate) fn is_ident_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

pub(crate) fn is_qualifier(word: &str) -> bool {
    matches!(
        word,
        "in" | "out"
            | "inout"
            | "const"
            | "uniform"
            | "attribute"
            | "varying"
            | "highp"
            | "mediump"
            | "lowp"
            | "flat"
            | "smooth"
            | "noperspective"
            | "invariant"
    )
}

/// Strip a trailing `//` comment (keeping strings intact is unnecessary here).
pub(crate) fn strip_line_comment(line: &str) -> &str {
    line.split("//").next().unwrap_or(line)
}

/// Whether `line` declares a variable of type `ty` (word boundary aware, so
/// `preTransformPoint` does not look like an `int` declaration).
pub(crate) fn declares_type(line: &str, ty: &str) -> bool {
    let bytes = line.as_bytes();
    let needle = ty.as_bytes();
    let mut i = 0;
    while i + needle.len() < bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let before_ok = i == 0 || !is_ident_char(bytes[i - 1]);
            let after = bytes[i + needle.len()];
            if before_ok && after.is_ascii_whitespace() {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// HLSL accepts `2` where GLSL ES requires `2.0`.  When a source line clearly
/// mixes literals with floating-point types, promote its integer literals.
pub(crate) fn floatify_int_literals(line: &str, float_names: &[String]) -> String {
    let code = strip_line_comment(line);
    let trimmed = code.trim_start();
    if trimmed.starts_with('#') {
        return line.to_string();
    }
    let lower = code.to_ascii_lowercase();
    // Index/bit contexts must keep integers, and declarations of integer
    // variables have their own semantics.
    for bad in [
        "[",
        "%",
        "<<",
        ">>",
        "&",
        "|",
        "^",
        "for (",
        "for(",
        "while",
        "switch",
        "case ",
        "bool ",
        "texelFetch",
        "textureSize",
        "bitfield",
        " gl_",
        "discard",
    ] {
        if lower.contains(bad) {
            return line.to_string();
        }
    }
    if declares_type(&lower, "int") || declares_type(&lower, "uint") {
        return line.to_string();
    }
    let has_float_ctx = lower.contains("float ")
        || lower.contains("vec2 ")
        || lower.contains("vec3 ")
        || lower.contains("vec4 ")
        || lower.contains("mat2 ")
        || lower.contains("mat3 ")
        || lower.contains("mat4 ")
        || lower.contains("double ")
        // Float constructors: `vec3(1)`, `float(2)`.
        || ["vec2(", "vec3(", "vec4(", "float(", "mat2(", "mat3(", "mat4("]
            .iter()
            .any(|c| code.contains(c))
        // Assignment/comparison involving a variable declared as float-like,
        // e.g. `v_TexCoord.w = 0;` in an otherwise integer-free line.
        || float_names.iter().any(|name| contains_word(code, name))
        || {
            let b = code.as_bytes();
            b.windows(2).any(|w| w[0] == b'.' && w[1].is_ascii_digit())
                || b.windows(2).any(|w| w[0].is_ascii_digit() && w[1] == b'.')
        };
    if !has_float_ctx {
        return line.to_string();
    }
    let bytes = code.as_bytes();
    let mut out = String::with_capacity(line.len() + 8);
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_digit() && (i == 0 || (!is_ident_char(bytes[i - 1]) && bytes[i - 1] != b'.'))
        {
            let start = i;
            // Hex literals keep their form.
            if bytes[i] == b'0' && i + 1 < bytes.len() && (bytes[i + 1] | 32) == b'x' {
                i += 2;
                while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                    i += 1;
                }
                while i < bytes.len() && is_ident_char(bytes[i]) {
                    i += 1;
                }
                out.push_str(&code[start..i]);
                continue;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let mut is_float = false;
            if i < bytes.len() && bytes[i] == b'.' {
                is_float = true;
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < bytes.len() && (bytes[i] | 32) == b'e' {
                is_float = true;
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let suffix_start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            out.push_str(&code[start..i]);
            if !is_float && i == suffix_start {
                out.push_str(".0");
            }
            continue;
        }
        let ch = code[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    // Preserve the original comment suffix, if any.
    if let Some(pos) = line.find("//") {
        out.push_str(&line[pos..]);
    }
    out
}

/// Collect identifiers declared as `int` / `uint` in the shader.
pub(crate) fn int_identifiers(src: &str) -> Vec<String> {
    let mut names = Vec::new();
    for raw in src.lines() {
        let line = strip_line_comment(raw);
        let mut from = 0usize;
        while let Some(pos) = line[from..].find("int ") {
            let abs = from + pos;
            let before_ok = abs == 0 || !is_ident_char(line.as_bytes()[abs - 1]);
            let mut i = abs + 4;
            let bytes = line.as_bytes();
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            if before_ok && i > start {
                let name = &line[start..i];
                if !names.iter().any(|n| n == name) {
                    names.push(name.to_string());
                }
            }
            from = abs + 4;
        }
    }
    names
}

/// Whether `word` occurs in `text` as a standalone identifier.
pub(crate) fn contains_word(text: &str, word: &str) -> bool {
    let bytes = text.as_bytes();
    let needle = word.as_bytes();
    if needle.is_empty() || needle.len() > bytes.len() {
        return false;
    }
    for i in 0..=bytes.len() - needle.len() {
        if &bytes[i..i + needle.len()] != needle {
            continue;
        }
        let before_ok = i == 0 || !is_ident_char(bytes[i - 1]);
        let after_ok = i + needle.len() == bytes.len() || !is_ident_char(bytes[i + needle.len()]);
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

/// Collect identifiers declared with a floating-point type (`float`, `vec*`,
/// `mat*`, `double`).  Used to recognise assignments such as
/// `v_TexCoord.w = 0;` as float contexts even though the line itself has no
/// type keyword.
pub(crate) fn float_identifiers(src: &str) -> Vec<String> {
    const TYPES: [&str; 9] = [
        "float", "double", "vec2", "vec3", "vec4", "mat2", "mat3", "mat4", "mat3x3",
    ];
    let mut names: Vec<String> = Vec::new();
    for raw in src.lines() {
        let line = strip_line_comment(raw);
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if !is_ident_start(bytes[i]) || (i > 0 && is_ident_char(bytes[i - 1])) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &line[start..i];
            if !TYPES.iter().any(|t| word.eq_ignore_ascii_case(t)) {
                continue;
            }
            let mut j = i;
            loop {
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j >= bytes.len() || !is_ident_start(bytes[j]) {
                    break;
                }
                let ns = j;
                while j < bytes.len() && is_ident_char(bytes[j]) {
                    j += 1;
                }
                let name = &line[ns..j];
                if !is_qualifier(name)
                    && !TYPES.iter().any(|t| name.eq_ignore_ascii_case(t))
                    && !names.iter().any(|n| n == name)
                {
                    names.push(name.to_string());
                }
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'[' {
                    while j < bytes.len() && bytes[j] != b']' {
                        j += 1;
                    }
                    j = (j + 1).min(bytes.len());
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                }
                if j < bytes.len() && bytes[j] == b',' {
                    j += 1;
                    continue;
                }
                break;
            }
        }
    }
    names
}

/// Wrap integer variables in `float(...)` when they appear next to an
/// arithmetic operator in a floating-point expression.  HLSL allows such
/// mixed arithmetic; GLSL ES does not.
pub(crate) fn wrap_int_vars(src: &str, extra_ints: &[String]) -> String {
    let mut ints = int_identifiers(src);
    for name in extra_ints {
        if !ints.iter().any(|n| n == name) {
            ints.push(name.clone());
        }
    }
    if ints.is_empty() {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 64);
    for raw in src.lines() {
        let code = strip_line_comment(raw);
        let trimmed = code.trim_start();
        let lower = code.to_ascii_lowercase();
        let skip = trimmed.starts_with('#')
            || lower.contains("for (")
            || lower.contains("for(")
            || lower.contains("while")
            || lower.contains("switch")
            || declares_type(&lower, "int")
            || declares_type(&lower, "uint")
            || lower.contains("[");
        if skip {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let bytes = raw.as_bytes();
        let mut line_out = String::with_capacity(raw.len() + 16);
        let mut i = 0;
        while i < bytes.len() {
            if is_ident_start(bytes[i]) && (i == 0 || !is_ident_char(bytes[i - 1])) {
                let start = i;
                while i < bytes.len() && is_ident_char(bytes[i]) {
                    i += 1;
                }
                let word = &raw[start..i];
                let prev_char = if start == 0 {
                    0
                } else {
                    raw.as_bytes()[start - 1]
                };
                // `.` field selections (`vec.x`) are not variables.
                if !ints.iter().any(|n| n == word) || prev_char == b'.' {
                    line_out.push_str(word);
                    continue;
                }
                let mut p = i;
                while p < bytes.len() && bytes[p].is_ascii_whitespace() {
                    p += 1;
                }
                let next = bytes.get(p).copied().unwrap_or(0);
                let prev_pos = raw[..start].trim_end().len();
                let prev = raw[..start]
                    .trim_end()
                    .as_bytes()
                    .last()
                    .copied()
                    .unwrap_or(0);
                let arith = (b"*/+-".contains(&next) || b"*/+-".contains(&prev))
                    && !(bytes.get(p + 1) == Some(&b'='))
                    && !(next == b'+' && bytes.get(p + 1) == Some(&b'+'))
                    && !(next == b'-' && bytes.get(p + 1) == Some(&b'-'))
                    && !(prev == b'+' && prev_pos >= 2 && bytes[prev_pos - 2] == b'+')
                    && !(prev == b'-' && prev_pos >= 2 && bytes[prev_pos - 2] == b'-');
                if arith && next != b'=' {
                    line_out.push_str("float(");
                    line_out.push_str(word);
                    line_out.push(')');
                } else {
                    line_out.push_str(word);
                }
                continue;
            }
            let ch = raw[i..].chars().next().unwrap();
            line_out.push(ch);
            i += ch.len_utf8();
        }
        out.push_str(&line_out);
        out.push('\n');
    }
    out
}

/// GLSL ES has no implicit conversion between `int` and `uint`, and Workshop
/// shaders only use `uint` for integer bookkeeping (`uint i = ...; arr[i]`).
/// Demote the type to `int` and drop unsigned literal suffixes.
pub(crate) fn demote_uint_types(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if is_ident_start(bytes[i]) && (i == 0 || !is_ident_char(bytes[i - 1])) {
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &src[start..i];
            out.push_str(if word == "uint" { "int" } else { word });
            continue;
        }
        if bytes[i].is_ascii_digit() && (i == 0 || !is_ident_char(bytes[i - 1])) {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.') {
                i += 1;
            }
            let token = &src[start..i];
            match token.strip_suffix(['u', 'U']) {
                Some(core) => out.push_str(core),
                None => out.push_str(token),
            }
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Column of the closing `)` matching the `(` at `open`, if balanced.
pub(crate) fn matching_paren(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(open) != Some(&b'(') {
        return None;
    }
    let mut depth = 0i32;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Length of a `.xyzw` / `.rgba` / `.stpq` swizzle starting at `i`.
pub(crate) fn parse_swizzle_len(text: &str, i: usize) -> (u8, usize) {
    let bytes = text.as_bytes();
    if bytes.get(i) != Some(&b'.') {
        return (0, i);
    }
    let mut j = i + 1;
    let mut n = 0u8;
    while j < bytes.len()
        && matches!(
            bytes[j],
            b'x' | b'y' | b'z' | b'w' | b'r' | b'g' | b'b' | b'a' | b's' | b't' | b'p' | b'q'
        )
    {
        n += 1;
        j += 1;
    }
    if n == 0 { (0, i) } else { (n, j) }
}

/// Best-effort width (1..=4) of an expression: how many vector components it
/// yields.  Used to emulate HLSL's implicit truncation/broadcast.
pub(crate) fn infer_width(
    expr: &str,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
) -> u8 {
    let Some(_depth) = DepthGuard::enter() else {
        return 0;
    };
    let bytes = expr.as_bytes();
    let mut i = 0usize;
    let mut max_w = 0u8;
    let mut atom = 0u8;
    let mut pending = false;
    while i < bytes.len() {
        let c = bytes[i];
        if is_ident_start(c) && (i == 0 || !is_ident_char(bytes[i - 1])) {
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &expr[start..i];
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'(' {
                let end = matching_paren(expr, j).unwrap_or(bytes.len());
                let args = &expr[j + 1..end];
                let w = match word {
                    "texSample2D" | "texture" | "textureLod" | "textureGrad" => 4,
                    "float" | "int" | "uint" | "bool" => 1,
                    "vec2" => 2,
                    "vec3" => 3,
                    "vec4" => 4,
                    "CAST2" => 2,
                    "CAST3" => 3,
                    "CAST4" => 4,
                    "CASTF" | "CASTI" | "CASTU" => 1,
                    _ => {
                        if let Some(&w) = funcs.get(word) {
                            w
                        } else if matches!(
                            word,
                            "dot" | "length" | "distance" | "determinant" | "any" | "all"
                        ) {
                            1
                        } else {
                            let mut w = 0u8;
                            for arg in split_top_level(args, ',') {
                                w = w.max(infer_width(arg, types, funcs));
                            }
                            w
                        }
                    }
                };
                atom = w;
                i = end + 1;
                let (sw, ni) = parse_swizzle_len(expr, i);
                if sw > 0 {
                    atom = sw;
                    i = ni;
                }
                pending = true;
                continue;
            }
            let mut w = *types.get(word).unwrap_or(&0);
            let (sw, ni) = parse_swizzle_len(expr, i);
            if sw > 0 {
                w = sw;
                i = ni;
            }
            atom = w;
            pending = true;
            continue;
        }
        if c == b'(' {
            let end = matching_paren(expr, i).unwrap_or(bytes.len());
            let mut w = infer_width(&expr[i + 1..end], types, funcs);
            i = (end + 1).min(bytes.len());
            let (sw, ni) = parse_swizzle_len(expr, i);
            if sw > 0 {
                w = sw;
                i = ni;
            }
            atom = w;
            pending = true;
            continue;
        }
        if c == b'.' {
            let (sw, ni) = parse_swizzle_len(expr, i);
            if sw > 0 {
                atom = sw;
                i = ni;
                pending = true;
                continue;
            }
        }
        if matches!(
            c,
            b'+' | b'-'
                | b'*'
                | b'/'
                | b'%'
                | b'?'
                | b':'
                | b','
                | b'<'
                | b'>'
                | b'='
                | b'&'
                | b'|'
        ) && pending
        {
            max_w = max_w.max(atom);
            atom = 0;
            pending = false;
        }
        i += 1;
    }
    if pending {
        max_w = max_w.max(atom);
    }
    max_w
}

/// Split `text` on `sep` at paren/bracket depth zero.
pub(crate) fn split_top_level(text: &str, sep: char) -> Vec<&str> {
    let bytes = text.as_bytes();
    let sep = sep as u8;
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if b == sep && depth == 0 {
            out.push(&text[start..i]);
            start = i + 1;
        }
    }
    out.push(&text[start..]);
    out
}

/// Index of the first top-level `=` that is a plain assignment (not `==`,
/// `<=`, `>=`, `!=`, `+=`, ...).
pub(crate) fn find_assignment(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    for i in 0..bytes.len() {
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 => {
                let next = bytes.get(i + 1).copied().unwrap_or(0);
                let prev = if i == 0 { 0 } else { bytes[i - 1] };
                if next == b'='
                    || matches!(
                        prev,
                        b'=' | b'<' | b'>' | b'!' | b'+' | b'-' | b'*' | b'/' | b'%'
                    )
                {
                    continue;
                }
                return Some(i);
            }
            _ => {}
        }
    }
    None
}

/// Map declared variable/parameter names to vector width.
pub(crate) fn identifier_widths(src: &str) -> HashMap<String, u8> {
    let mut map: HashMap<String, u8> = HashMap::new();
    for raw in src.lines() {
        let line = strip_line_comment(raw);
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if !is_ident_start(bytes[i]) || (i > 0 && is_ident_char(bytes[i - 1])) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let width = match &line[start..i] {
                "float" => 1,
                "vec2" => 2,
                "vec3" => 3,
                "vec4" => 4,
                _ => 0,
            };
            if width == 0 {
                continue;
            }
            let mut j = i;
            loop {
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j >= bytes.len() || !is_ident_start(bytes[j]) {
                    break;
                }
                let ns = j;
                while j < bytes.len() && is_ident_char(bytes[j]) {
                    j += 1;
                }
                let name = &line[ns..j];
                if !is_qualifier(name) && !matches!(name, "float" | "vec2" | "vec3" | "vec4") {
                    use std::collections::hash_map::Entry;
                    match map.entry(name.to_string()) {
                        Entry::Vacant(e) => {
                            e.insert(width);
                        }
                        Entry::Occupied(mut e) => {
                            // Same name declared with a different type (often in
                            // mutually exclusive `#if` branches): its type is
                            // ambiguous, so never use it for coercion.
                            if *e.get() != width {
                                e.insert(0);
                            }
                        }
                    }
                }
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'[' {
                    while j < bytes.len() && bytes[j] != b']' {
                        j += 1;
                    }
                    j = (j + 1).min(bytes.len());
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                }
                if j < bytes.len() && bytes[j] == b',' {
                    j += 1;
                    continue;
                }
                break;
            }
        }
    }
    map
}

/// Map user function names to their return width.
pub(crate) fn function_widths(src: &str) -> HashMap<String, u8> {
    let mut map: HashMap<String, u8> = HashMap::new();
    for raw in src.lines() {
        let line = strip_line_comment(raw);
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if !is_ident_start(bytes[i]) || (i > 0 && is_ident_char(bytes[i - 1])) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let width = match &line[start..i] {
                "float" => 1,
                "vec2" => 2,
                "vec3" => 3,
                "vec4" => 4,
                _ => 0,
            };
            if width == 0 {
                continue;
            }
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let ns = j;
            if j >= bytes.len() || !is_ident_start(bytes[j]) {
                continue;
            }
            while j < bytes.len() && is_ident_char(bytes[j]) {
                j += 1;
            }
            let name = &line[ns..j];
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'(' {
                map.entry(name.to_string()).or_insert(width);
            }
        }
    }
    map
}

/// Collect widths of object-like `#define NAME expr` macros so mixed-width
/// arithmetic (e.g. `v_TexCoord - texScaleCenter`) knows macro operand sizes.
pub(crate) fn collect_define_widths(
    src: &str,
    types: &mut HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
) {
    let mut defs: Vec<(&str, &str)> = Vec::new();
    for raw in src.lines() {
        let code = strip_line_comment(raw).trim();
        let Some(rest) = code.strip_prefix("#define ") else {
            continue;
        };
        let rest = rest.trim_start();
        let name_end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if name_end == 0 {
            continue;
        }
        // Skip function-like macros `#define FOO(x) ...`.
        if rest.as_bytes().get(name_end) == Some(&b'(') {
            continue;
        }
        let name = &rest[..name_end];
        let rhs = rest[name_end..].trim();
        if !rhs.is_empty() && !types.contains_key(name) {
            defs.push((name, rhs));
        }
    }
    for _ in 0..2 {
        for &(name, rhs) in &defs {
            if !types.contains_key(name) {
                let w = infer_width(rhs, types, funcs);
                if w > 0 {
                    types.insert(name.to_string(), w);
                }
            }
        }
    }
}

/// Strip stray HLSL semicolons on `#if`/`#elif` lines and accidental swizzle
/// suffixes on top-level `in`/`out` varying declarations.
pub(crate) fn sanitize_preprocessor_and_varyings(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut depth = 0i32;
    for raw in src.lines() {
        let code = strip_line_comment(raw);
        let comment = if code.len() < raw.len() {
            &raw[code.len()..]
        } else {
            ""
        };
        let trimmed = code.trim_start();
        let mut line = raw.to_string();
        if (trimmed.starts_with("#if") || trimmed.starts_with("#elif"))
            && code.trim_end().ends_with(';')
        {
            let clean = code.trim_end().trim_end_matches(';').trim_end();
            line = if comment.is_empty() {
                clean.to_string()
            } else {
                format!("{clean} {comment}")
            };
        } else if depth == 0 && (trimmed.starts_with("in ") || trimmed.starts_with("out ")) {
            if let Some(semi) = code.find(';') {
                let before_semi = code[..semi].trim_end();
                if let Some(dot) = before_semi.rfind('.') {
                    let swz = &before_semi[dot + 1..];
                    if !swz.is_empty()
                        && swz.bytes().all(|c| {
                            matches!(
                                c,
                                b'x' | b'y'
                                    | b'z'
                                    | b'w'
                                    | b'r'
                                    | b'g'
                                    | b'b'
                                    | b'a'
                                    | b's'
                                    | b't'
                                    | b'p'
                                    | b'q'
                            )
                        })
                    {
                        line = format!("{}{}{comment}", &code[..dot], &code[semi..]);
                    }
                }
            }
        }
        depth += code.matches('{').count() as i32;
        depth -= code.matches('}').count() as i32;
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Map `(function name, arity)` to parameter type codes:
/// `1..=4` = `float`/`vec2`/`vec3`/`vec4`, `-1` = `int`, `-2` = `uint`, `0` = other.
pub(crate) fn function_params(
    src: &str,
    types: &HashMap<String, u8>,
) -> HashMap<(String, usize), Vec<Vec<i8>>> {
    let mut map: HashMap<(String, usize), Vec<Vec<i8>>> = HashMap::new();
    let text = src;
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if !is_ident_start(bytes[i]) || (i > 0 && is_ident_char(bytes[i - 1])) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && is_ident_char(bytes[i]) {
            i += 1;
        }
        let word = &text[start..i];
        if !matches!(
            word,
            "void" | "float" | "vec2" | "vec3" | "vec4" | "int" | "uint" | "bool"
        ) {
            continue;
        }
        let mut j = i;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        let ns = j;
        if j >= bytes.len() || !is_ident_start(bytes[j]) {
            continue;
        }
        while j < bytes.len() && is_ident_char(bytes[j]) {
            j += 1;
        }
        let name = &text[ns..j];
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if bytes.get(j) != Some(&b'(') {
            continue;
        }
        let Some(end) = matching_paren(text, j) else {
            continue;
        };
        let params_src = &text[j + 1..end];
        let mut widths = Vec::new();
        if !params_src.trim().is_empty() {
            for param in split_top_level(params_src, ',') {
                let mut kind = 0i8;
                for token in param.split_whitespace() {
                    if is_qualifier(token) {
                        continue;
                    }
                    kind = match token {
                        "int" => -1,
                        "uint" => -2,
                        "float" => 1,
                        "vec2" => 2,
                        "vec3" => 3,
                        "vec4" => 4,
                        _ => (*types.get(token).unwrap_or(&0)) as i8,
                    };
                    if kind != 0 {
                        break;
                    }
                }
                widths.push(kind);
            }
        }
        map.entry((name.to_string(), widths.len()))
            .or_default()
            .push(widths);
        i = end + 1;
    }
    map
}

/// Rename user definitions that collide with GLSL ES built-ins (notably
/// `float mod(float, float)`, which is illegal in GLSL ES 3.00).
pub(crate) fn rename_builtin_redefinitions(src: &str) -> String {
    const BUILTINS: [&str; 12] = [
        "mod",
        "mix",
        "pow",
        "max",
        "min",
        "clamp",
        "saturate",
        "step",
        "smoothstep",
        "fract",
        "lerp",
        "frac",
    ];
    let mut out = String::with_capacity(src.len());
    for raw in src.lines() {
        let trimmed = raw.trim_start();
        let indent = &raw[..raw.len() - trimmed.len()];
        let mut rebuilt = None;
        for ty in ["void", "float", "vec2", "vec3", "vec4"] {
            if let Some(rest) = trimmed.strip_prefix(ty) {
                if !rest.starts_with(|c: char| c.is_whitespace()) {
                    continue;
                }
                let rest = rest.trim_start();
                let name_end = rest
                    .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                let name = &rest[..name_end];
                let after = rest[name_end..].trim_start();
                if BUILTINS.contains(&name) && after.starts_with('(') {
                    rebuilt = Some(format!("{indent}{ty} we_user_{name}{}", &rest[name_end..]));
                }
                break;
            }
        }
        if let Some(line) = rebuilt {
            out.push_str(&line);
        } else {
            out.push_str(raw);
        }
        out.push('\n');
    }
    out
}

/// True when the expression consists only of numeric literals and operators
/// (no identifiers), i.e. it evaluates to a scalar.
pub(crate) fn is_literal_expression(expr: &str) -> bool {
    !expr.is_empty()
        && expr.chars().all(|c| {
            c.is_ascii_digit()
                || matches!(
                    c,
                    '.' | '+'
                        | '-'
                        | '*'
                        | '/'
                        | '%'
                        | '('
                        | ')'
                        | ' '
                        | '\t'
                        | 'e'
                        | 'E'
                        | 'f'
                        | 'F'
                )
        })
}

pub(crate) fn coerce_expr(
    expr: &str,
    lhs_width: u8,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
    ints: &[String],
) -> String {
    let trimmed = expr.trim();
    if trimmed.is_empty() || lhs_width == 0 {
        return expr.to_string();
    }
    if lhs_width == 1 && trimmed.starts_with("int(") {
        return format!("float({trimmed})");
    }
    // Integer variables and integer combo macros expand to `int` literals,
    // which GLSL ES will not convert implicitly.
    if lhs_width > 0 && ints.iter().any(|n| n == trimmed) {
        return if lhs_width == 1 {
            format!("float({trimmed})")
        } else {
            format!("vec{lhs_width}({trimmed})")
        };
    }
    let mut rhs_width = infer_width(trimmed, types, funcs);
    if rhs_width == 0 && is_literal_expression(trimmed) {
        rhs_width = 1;
    }
    if rhs_width > lhs_width && lhs_width < 4 {
        let swizzle = match lhs_width {
            1 => "x",
            2 => "xy",
            _ => "rgb",
        };
        return format!("({trimmed}).{swizzle}");
    }
    if rhs_width == 1 && (2..=4).contains(&lhs_width) {
        return format!("vec{lhs_width}({trimmed})");
    }
    expr.to_string()
}

/// Insert swizzles/constructors so assignments match GLSL ES types where HLSL
/// would implicitly truncate or broadcast.
pub(crate) fn coerce_assignments(
    src: &str,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
    ints: &[String],
) -> String {
    let mut out = String::with_capacity(src.len() + 128);
    for raw in src.lines() {
        out.push_str(&coerce_assignment_line(raw, types, funcs, ints));
        out.push('\n');
    }
    out
}

/// Width of an assignment target such as `albedo`, `albedo.rgb` or `uv.x`.
pub(crate) fn assign_target_width(lhs: &str, types: &HashMap<String, u8>) -> Option<u8> {
    let base = lhs.split('.').next().unwrap_or(lhs);
    if base.is_empty() || !base.bytes().all(is_ident_char) {
        return None;
    }
    let rest = &lhs[base.len()..];
    if rest.is_empty() {
        return types.get(base).copied().filter(|&w| w > 0);
    }
    let swz = rest.strip_prefix('.')?;
    if swz.is_empty() || !swz.bytes().all(is_swizzle_char) {
        return None;
    }
    Some(swz.len() as u8)
}

pub(crate) fn is_swizzle_char(b: u8) -> bool {
    matches!(
        b,
        b'x' | b'y' | b'z' | b'w' | b'r' | b'g' | b'b' | b'a' | b's' | b't' | b'p' | b'q'
    )
}

pub(crate) fn coerce_assignment_line(
    raw: &str,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
    ints: &[String],
) -> String {
    let Some(_depth) = DepthGuard::enter() else {
        return raw.to_string();
    };
    let code = strip_line_comment(raw);
    let trimmed = code.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return raw.to_string();
    }
    let comment = raw.find("//").map(|p| &raw[p..]).unwrap_or("");
    let raw_trimmed = raw.trim_start();
    let indent = &raw[..raw.len() - raw_trimmed.len()];

    let first_word = trimmed
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map(|p| &trimmed[..p])
        .unwrap_or(trimmed);
    let decl_width = match first_word {
        "float" => 1,
        "vec2" => 2,
        "vec3" => 3,
        "vec4" => 4,
        _ => 0,
    };
    let decl_int = matches!(first_word, "int" | "uint");

    if decl_width > 0 || decl_int {
        let rest = trimmed[first_word.len()..].trim_start();
        let semi = match rest.find(';') {
            Some(p) => p,
            None => return raw.to_string(),
        };
        let body = &rest[..semi];
        // Function definition/prototype: `vec3 foo(...)`.
        if let Some(paren) = body.find('(') {
            if body.find('=').is_none_or(|eq| paren < eq) {
                return raw.to_string();
            }
        }
        let mut pieces = Vec::new();
        for declarator in split_top_level(body, ',') {
            if declarator.contains('[') || declarator.trim().is_empty() {
                pieces.push(declarator.to_string());
                continue;
            }
            if let Some(eq) = find_assignment(declarator) {
                let lhs = &declarator[..eq];
                let rhs = declarator[eq + 1..].trim();
                let coerced = if decl_int {
                    coerce_int_expr(rhs, first_word, types, funcs)
                } else {
                    coerce_expr(rhs, decl_width, types, funcs, ints)
                };
                pieces.push(format!("{lhs}= {coerced}"));
            } else {
                pieces.push(declarator.to_string());
            }
        }
        let tail_code = &rest[semi + 1..];
        let tail = if tail_code.trim().is_empty() {
            String::new()
        } else {
            format!(
                " {}",
                coerce_assignment_line(tail_code, types, funcs, ints).trim_start()
            )
        };
        return format!("{indent}{first_word} {};{tail}{comment}", pieces.join(", "));
    }

    // Plain assignment: `<ident> = <expr>;` or `<ident>.rgb = <expr>;`
    let Some(eq) = find_assignment(trimmed) else {
        return raw.to_string();
    };
    let lhs = trimmed[..eq].trim();
    let Some(lhs_width) = assign_target_width(lhs, types) else {
        return raw.to_string();
    };
    let Some(semi) = trimmed[eq + 1..].find(';') else {
        return raw.to_string();
    };
    let rhs = trimmed[eq + 1..eq + 1 + semi].trim();
    let coerced = coerce_expr(rhs, lhs_width, types, funcs, ints);
    let tail_code = &trimmed[eq + 1 + semi + 1..];
    let tail = if tail_code.trim().is_empty() {
        String::new()
    } else {
        format!(
            " {}",
            coerce_assignment_line(tail_code, types, funcs, ints).trim_start()
        )
    };
    format!("{indent}{lhs} = {coerced};{tail}{comment}")
}

pub(crate) fn coerce_int_expr(
    expr: &str,
    ty: &str,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
) -> String {
    let trimmed = expr.trim();
    if trimmed.is_empty() || trimmed.starts_with(&format!("{ty}(")) {
        return expr.to_string();
    }
    if let Some(lit) = strip_whole_float_suffix(trimmed) {
        return if ty == "uint" {
            format!("{lit}u")
        } else {
            lit.to_string()
        };
    }
    let w = infer_width(trimmed, types, funcs);
    let has_float = w >= 1
        || trimmed.contains('.')
        || contains_word(trimmed, "mod")
        || contains_word(trimmed, "floor")
        || contains_word(trimmed, "ceil")
        || contains_word(trimmed, "round");
    if has_float {
        if w > 1 {
            return format!("{ty}(({trimmed}).x)");
        }
        return format!("{ty}({trimmed})");
    }
    expr.to_string()
}

pub(crate) fn strip_whole_float_suffix(s: &str) -> Option<&str> {
    let core = s.strip_suffix(['f', 'F']).unwrap_or(s);
    let num = core.strip_suffix(".0")?;
    let digits = num.strip_prefix(['-', '+']).unwrap_or(num);
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(num)
}

/// Builtins that only accept floating-point arguments in GLSL ES.
const FLOAT_BUILTINS: &[&str] = &[
    "step",
    "smoothstep",
    "mix",
    "pow",
    "fract",
    "floor",
    "ceil",
    "round",
    "trunc",
    "sqrt",
    "inversesqrt",
    "exp",
    "exp2",
    "log",
    "log2",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "mod",
    "normalize",
    "dot",
    "cross",
    "length",
    "distance",
    "reflect",
    "refract",
];

/// Coerce arguments of calls to user-defined functions (HLSL lets a `vec4`
/// argument bind to a `vec3` parameter by truncation, and integer literals
/// promoted earlier to `.0` bind back to `int`/`uint` parameters).
pub(crate) fn coerce_call_args(
    src: &str,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
    params: &HashMap<(String, usize), Vec<Vec<i8>>>,
    ints: &[String],
) -> String {
    let Some(_depth) = DepthGuard::enter() else {
        return src.to_string();
    };
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 64);
    let mut i = 0usize;
    while i < bytes.len() {
        if is_ident_start(bytes[i]) && (i == 0 || !is_ident_char(bytes[i - 1])) {
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &src[start..i];
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if bytes.get(j) == Some(&b'(') {
                if let Some(end) = matching_paren(src, j) {
                    let args = &src[j + 1..end];
                    let arg_list = if args.trim().is_empty() {
                        Vec::new()
                    } else {
                        split_top_level(args, ',')
                    };
                    if let Some(overloads) = params.get(&(word.to_string(), arg_list.len())) {
                        // Skip the definition itself: the preceding token is a type.
                        let mut k = start;
                        while k > 0 && src.as_bytes()[k - 1].is_ascii_whitespace() {
                            k -= 1;
                        }
                        let mut w = k;
                        while w > 0 && is_ident_char(src.as_bytes()[w - 1]) {
                            w -= 1;
                        }
                        let prev = &src[w..k];
                        if matches!(
                            prev,
                            "float" | "vec2" | "vec3" | "vec4" | "void" | "int" | "uint" | "bool"
                        ) {
                            out.push_str(word);
                            continue;
                        }
                        let mut coerced = Vec::new();
                        for (idx, arg) in arg_list.into_iter().enumerate() {
                            let first = overloads[0].get(idx).copied().unwrap_or(0);
                            let agreed = overloads
                                .iter()
                                .all(|sig| sig.get(idx).copied().unwrap_or(0) == first);
                            if !agreed || first == 0 || arg.trim().is_empty() {
                                coerced.push(arg.to_string());
                                continue;
                            }
                            let nested = coerce_call_args(arg, types, funcs, params, ints);
                            let c = if first == -1 {
                                coerce_int_expr(&nested, "int", types, funcs)
                            } else if first == -2 {
                                coerce_int_expr(&nested, "uint", types, funcs)
                            } else {
                                coerce_expr(&nested, first as u8, types, funcs, ints)
                            };
                            coerced.push(c);
                        }
                        out.push_str(word);
                        out.push('(');
                        out.push_str(&coerced.join(", "));
                        out.push(')');
                        i = end + 1;
                        continue;
                    }
                    // GLSL builtins take floats, but HLSL happily passes an
                    // integer variable (`step(0.5, nodeNum)`).
                    if FLOAT_BUILTINS.contains(&word) && !arg_list.is_empty() {
                        let mut coerced = Vec::new();
                        for arg in arg_list {
                            let nested = coerce_call_args(arg, types, funcs, params, ints);
                            let t = nested.trim();
                            if ints.iter().any(|n| n == t) {
                                coerced.push(format!("float({t})"));
                            } else {
                                coerced.push(nested);
                            }
                        }
                        out.push_str(word);
                        out.push('(');
                        out.push_str(&coerced.join(", "));
                        out.push(')');
                        i = end + 1;
                        continue;
                    }
                }
            }
            out.push_str(word);
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Column of the `(` matching the `)` at `close`, scanning backwards.
pub(crate) fn matching_paren_back(text: &str, close: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(close) != Some(&b')') {
        return None;
    }
    let mut depth = 0i32;
    let mut i = close as isize;
    while i >= 0 {
        match bytes[i as usize] {
            b')' => depth += 1,
            b'(' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i as usize);
                }
            }
            _ => {}
        }
        i -= 1;
    }
    None
}

pub(crate) fn swizzle_for_width(w: u8) -> &'static str {
    match w {
        1 => "x",
        2 => "xy",
        3 => "xyz",
        _ => "xyzw",
    }
}

/// Locate the operand immediately before the operator at `op`.
pub(crate) fn left_atom(
    text: &str,
    op: usize,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
) -> Option<(usize, usize, u8)> {
    let bytes = text.as_bytes();
    if op == 0 {
        return None;
    }
    let mut j = op - 1;
    if bytes[j].is_ascii_whitespace() {
        while j > 0 && bytes[j].is_ascii_whitespace() {
            j -= 1;
        }
        if bytes[j].is_ascii_whitespace() {
            return None;
        }
    }
    let end = j + 1;
    if bytes[j] == b')' {
        let open = matching_paren_back(text, j)?;
        let mut start = open;
        let mut k = open;
        while k > 0 && bytes[k - 1].is_ascii_whitespace() {
            k -= 1;
        }
        if k > 0 && is_ident_char(bytes[k - 1]) {
            let mut s = k;
            while s > 0 && is_ident_char(bytes[s - 1]) {
                s -= 1;
            }
            start = s;
        }
        let w = if bytes[start].is_ascii_digit() {
            1
        } else {
            infer_width(&text[start..end], types, funcs)
        };
        return Some((start, end, w));
    }
    if is_ident_char(bytes[j]) {
        let mut start = end;
        loop {
            let mut s = start;
            while s > 0 && is_ident_char(bytes[s - 1]) {
                s -= 1;
            }
            if s < start {
                start = s;
            }
            if start > 0 && bytes[start - 1] == b'.' {
                start -= 1;
                continue;
            }
            break;
        }
        let w = if bytes[start].is_ascii_digit() {
            1
        } else {
            infer_width(&text[start..end], types, funcs)
        };
        return Some((start, end, w));
    }
    if bytes[j].is_ascii_digit() {
        let mut start = end;
        while start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
            start -= 1;
        }
        return Some((start, end, 1));
    }
    None
}

/// Locate the operand immediately after the operator at `op`.
pub(crate) fn right_atom(
    text: &str,
    op: usize,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
) -> Option<(usize, usize, u8)> {
    let bytes = text.as_bytes();
    let mut j = op + 1;
    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
        j += 1;
    }
    while j < bytes.len() && (bytes[j] == b'-' || bytes[j] == b'+') {
        j += 1;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
    }
    if j >= bytes.len() {
        return None;
    }
    let start = j;
    if bytes[j] == b'(' {
        let close = matching_paren(text, j)?;
        let end = close + 1;
        let w = if bytes[start].is_ascii_digit() {
            1
        } else {
            infer_width(&text[start..end], types, funcs)
        };
        return Some((start, end, w));
    }
    if is_ident_start(bytes[j]) {
        while j < bytes.len() && is_ident_char(bytes[j]) {
            j += 1;
        }
        loop {
            if j < bytes.len() && bytes[j] == b'.' {
                let (sw, ni) = parse_swizzle_len(text, j);
                if sw == 0 {
                    break;
                }
                j = ni;
                continue;
            }
            break;
        }
        let mut k = j;
        while k < bytes.len() && bytes[k].is_ascii_whitespace() {
            k += 1;
        }
        if k < bytes.len() && bytes[k] == b'(' {
            if let Some(close) = matching_paren(text, k) {
                j = close + 1;
            }
        }
        let w = infer_width(&text[start..j], types, funcs);
        return Some((start, j, w));
    }
    if bytes[j].is_ascii_digit() {
        while j < bytes.len()
            && (bytes[j].is_ascii_digit()
                || bytes[j] == b'.'
                || bytes[j] == b'e'
                || bytes[j] == b'E')
        {
            j += 1;
        }
        return Some((start, j, 1));
    }
    None
}

/// Find the start of the enclosing left-hand arithmetic subexpression before
/// `op` (respecting parentheses and `*`/`/` vs `+`/`-` precedence).
pub(crate) fn left_subexpr_start(text: &str, op: usize, is_mul_div: bool) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut i = op;
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b')' | b']' => depth += 1,
            b'(' | b'[' => {
                if depth == 0 {
                    return skip_ws(text, i + 1);
                }
                depth -= 1;
            }
            b',' | b'=' | b';' | b'?' | b':' | b'<' | b'>' | b'&' | b'|' | b'!' if depth == 0 => {
                return skip_ws(text, i + 1);
            }
            b'+' | b'-' if is_mul_div && depth == 0 => {
                // Only stop if binary `+`/`-`.
                let mut p = i;
                while p > 0 && bytes[p - 1].is_ascii_whitespace() {
                    p -= 1;
                }
                let binary = p > 0
                    && !matches!(
                        bytes[p - 1],
                        b'(' | b','
                            | b'='
                            | b'<'
                            | b'>'
                            | b'!'
                            | b'+'
                            | b'-'
                            | b'*'
                            | b'/'
                            | b'%'
                            | b'&'
                            | b'|'
                            | b'?'
                            | b':'
                    );
                if binary {
                    return skip_ws(text, i + 1);
                }
            }
            _ => {}
        }
    }
    skip_ws(text, 0)
}

pub(crate) fn skip_ws(text: &str, mut pos: usize) -> usize {
    let bytes = text.as_bytes();
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    pos
}

/// HLSL shaders in the Workshop occasionally mix vector widths in arithmetic
/// (`vec3 - vec2`).  GLSL ES rejects this, so truncate the wider operand to the
/// narrower width.
pub(crate) fn coerce_mixed_arithmetic(
    src: &str,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
) -> String {
    let mut out = String::with_capacity(src.len() + 64);
    for raw in src.lines() {
        let mut line = raw.to_string();
        for _ in 0..16 {
            let code = strip_line_comment(&line).to_string();
            let trimmed = code.trim_start();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                break;
            }
            let bytes = code.as_bytes();
            let mut edit: Option<(usize, usize, String)> = None;
            let mut i = 0usize;
            while i < bytes.len() {
                let c = bytes[i];
                if matches!(c, b'+' | b'-' | b'*' | b'/' | b'%') {
                    let next = bytes.get(i + 1).copied().unwrap_or(0);
                    let prev = if i == 0 { 0 } else { bytes[i - 1] };
                    if next == b'=' || next == c || prev == c {
                        i += 1;
                        continue;
                    }
                    let mut p = i;
                    while p > 0 && bytes[p - 1].is_ascii_whitespace() {
                        p -= 1;
                    }
                    let prev_char = if p == 0 { 0 } else { bytes[p - 1] };
                    let unary = p == 0
                        || matches!(
                            prev_char,
                            b'(' | b','
                                | b'='
                                | b'<'
                                | b'>'
                                | b'!'
                                | b'+'
                                | b'-'
                                | b'*'
                                | b'/'
                                | b'%'
                                | b'&'
                                | b'|'
                                | b'?'
                        );
                    if unary {
                        i += 1;
                        continue;
                    }
                    if let (Some((_, le, lw)), Some((_, re, rw))) = (
                        left_atom(&code, i, types, funcs),
                        right_atom(&code, i, types, funcs),
                    ) {
                        if lw >= 2 && rw >= 2 && lw != rw {
                            let swizzle = swizzle_for_width(lw.min(rw));
                            if lw > rw {
                                edit = Some((le, le, format!(".{swizzle}")));
                            } else {
                                edit = Some((re, re, format!(".{swizzle}")));
                            }
                            break;
                        }
                        if lw <= 1 && rw >= 2 && matches!(c, b'+' | b'-' | b'*' | b'/') {
                            let sub_start = left_subexpr_start(&code, i, matches!(c, b'*' | b'/'));
                            if sub_start < le {
                                let sub_w = infer_width(&code[sub_start..le], types, funcs);
                                if sub_w > rw {
                                    let swizzle = swizzle_for_width(rw);
                                    edit = Some((
                                        sub_start,
                                        le,
                                        format!("({}).{swizzle}", &code[sub_start..le]),
                                    ));
                                    break;
                                }
                            }
                        }
                    }
                }
                i += 1;
            }
            match edit {
                Some((s, e, rep)) => line.replace_range(s..e, &rep),
                None => break,
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Move non-constant global initializers (e.g. referencing uniforms or other
/// non-const globals) into `main()`; GLSL ES requires constant expressions on globals.
pub(crate) fn hoist_global_initializers(src: &str) -> String {
    let mut non_const: Vec<String> = Vec::new();
    for raw in src.lines() {
        let line = strip_line_comment(raw).trim_start();
        if let Some(rest) = line.strip_prefix("uniform ") {
            if let Some(eq) = find_assignment(rest) {
                let lhs = rest[..eq].trim();
                if let Some(name) = lhs.split_whitespace().last() {
                    non_const.push(name.trim_end_matches(['[', ']']).to_string());
                }
            } else {
                let lhs = rest.trim().trim_end_matches(';').trim();
                if let Some(name) = lhs.split_whitespace().last() {
                    let name = name.split('[').next().unwrap_or(name);
                    non_const.push(name.to_string());
                }
            }
        }
    }

    let mut depth = 0i32;
    let mut lines: Vec<String> = Vec::new();
    let mut assigns: Vec<(String, String)> = Vec::new();
    // Enclosing preprocessor condition of the declaration site, so hoisted
    // assignments stay guarded (`mat3 colorMatrix` lives inside
    // `#if PROPERTIES == 6`, together with the uniforms it uses).
    let mut conds: Vec<String> = Vec::new();
    for raw in src.lines() {
        let code = strip_line_comment(raw);
        let trimmed = code.trim_start();
        if let Some(rest) = trimmed.strip_prefix('#') {
            let directive = rest.trim_start();
            if let Some(c) = directive.strip_prefix("ifdef ") {
                conds.push(format!("defined({})", c.trim()));
            } else if let Some(c) = directive.strip_prefix("ifndef ") {
                conds.push(format!("!defined({})", c.trim()));
            } else if let Some(c) = directive.strip_prefix("if ") {
                conds.push(c.trim().to_string());
            } else if let Some(c) = directive.strip_prefix("elif ") {
                if let Some(prev) = conds.pop() {
                    conds.push(format!("!({prev}) && ({})", c.trim()));
                }
            } else if directive.starts_with("else") {
                if let Some(prev) = conds.pop() {
                    conds.push(format!("!({prev})"));
                }
            } else if directive.starts_with("endif") {
                conds.pop();
            }
        }
        let mut replaced = raw.to_string();
        if depth == 0 && !trimmed.starts_with('#') && !trimmed.starts_with("const ") {
            let first_word = trimmed
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .map(|p| &trimmed[..p])
                .unwrap_or(trimmed);
            let is_val_type = matches!(
                first_word,
                "float" | "vec2" | "vec3" | "vec4" | "mat2" | "mat3" | "mat4" | "int" | "uint"
            );
            if is_val_type && trimmed.contains(';') {
                let rest = trimmed[first_word.len()..].trim_start();
                let body = &rest[..rest.find(';').unwrap()];
                if !body.contains('(')
                    || body
                        .find('=')
                        .is_some_and(|eq| eq < body.find('(').unwrap())
                {
                    if let Some(eq) = find_assignment(body) {
                        let lhs = body[..eq].trim();
                        let rhs = body[eq + 1..].trim();
                        if !lhs.contains(',') && !lhs.contains('[') {
                            let name = lhs.split_whitespace().last().unwrap_or(lhs);
                            if non_const.iter().any(|u| contains_word(rhs, u)) {
                                let indent = &raw[..raw.len() - raw.trim_start().len()];
                                replaced = format!("{indent}{first_word} {name};");
                                assigns.push((conds.join(" && "), format!("{name} = {rhs};")));
                            }
                            non_const.push(name.to_string());
                        }
                    } else if !body.contains(',') && !body.contains('[') {
                        if let Some(name) = body.split_whitespace().last() {
                            non_const.push(name.to_string());
                        }
                    }
                }
            }
        }
        lines.push(replaced);
        depth += code.matches('{').count() as i32;
        depth -= code.matches('}').count() as i32;
    }
    let mut out = lines.join("\n");
    if !assigns.is_empty() {
        if let Some(pos) = out.find("void main") {
            if let Some(open) = out[pos..].find('{') {
                let at = pos + open + 1;
                let mut insert = String::new();
                for (guard, assign) in &assigns {
                    insert.push('\n');
                    if guard.is_empty() {
                        insert.push('\t');
                    } else {
                        insert.push_str(&format!("#if {guard}\n\t"));
                    }
                    insert.push_str(assign);
                    if !guard.is_empty() {
                        insert.push_str("\n#endif");
                    }
                }
                out.insert_str(at, &insert);
            }
        }
    }
    out
}

/// Names defined by object-like `#define NAME <integer>` macros.  GLSL ES
/// treats those as `int`, while the surrounding HLSL arithmetic often expects
/// floats (`albedo /= kernel + kernel + 2.0`).
pub(crate) fn int_define_names(src: &str) -> Vec<String> {
    let mut names = Vec::new();
    for raw in src.lines() {
        let line = strip_line_comment(raw).trim();
        let Some(rest) = line.strip_prefix("#define ") else {
            continue;
        };
        let rest = rest.trim_start();
        let name_end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if name_end == 0 {
            continue;
        }
        let name = &rest[..name_end];
        let value = rest[name_end..].trim();
        if value.is_empty() || value.starts_with('(') {
            continue;
        }
        let value = value.strip_prefix('-').unwrap_or(value);
        if !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()) {
            names.push(name.to_string());
        }
    }
    names
}

/// True when `text` contains a comparison operator at paren depth zero.
pub(crate) fn has_comparison(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    for i in 0..bytes.len() {
        match bytes[i] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'<' | b'>' => {
                if depth == 0 {
                    // Exclude shift operators.
                    if bytes.get(i + 1) == Some(&bytes[i]) {
                        continue;
                    }
                    return true;
                }
            }
            b'=' => {
                if depth == 0 && bytes.get(i + 1) == Some(&b'=') {
                    return true;
                }
            }
            b'!' if depth == 0 && bytes.get(i + 1) == Some(&b'=') => {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// HLSL allows `bool * float` and `float > bool`; GLSL ES does not.  Wrap
/// comparison groups and `bool` variables that end up as arithmetic or
/// relational operands in `float(...)`.
pub(crate) fn coerce_bool_arithmetic(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + 32);
    for raw in src.lines() {
        let code = strip_line_comment(raw);
        let trimmed = code.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.contains("bool ") {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let bytes = code.as_bytes();
        let mut wraps: Vec<(usize, usize)> = Vec::new();
        for i in 0..bytes.len() {
            if bytes[i] != b'(' {
                continue;
            }
            let Some(close) = matching_paren(code, i) else {
                continue;
            };
            if !has_comparison(&code[i + 1..close]) {
                continue;
            }
            let before = code[..i].trim_end().as_bytes().last().copied().unwrap_or(0);
            let after = code[close + 1..]
                .trim_start()
                .as_bytes()
                .first()
                .copied()
                .unwrap_or(0);
            // Arithmetic or a relational comparison against the boolean
            // group (`luma > (threshold != 0.0)`), but not a logical
            // operator or `!`, where a bool operand is required.
            let arithmetic =
                |c: u8| matches!(c, b'*' | b'+' | b'-' | b'/' | b'%' | b'=' | b'>' | b'<');
            // A comparison group followed by `?` is a ternary condition,
            // unless it is the right operand of a comparison
            // (`luma > (threshold != 0.0) ? a : b`), which HLSL reads as
            // `luma > (threshold != 0 ? 1 : 0)`.
            if after == b'?' && !matches!(before, b'>' | b'<') {
                continue;
            }
            if arithmetic(before) || arithmetic(after) {
                wraps.push((i, close));
            }
        }
        if wraps.is_empty() {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let mut inserts: Vec<(usize, &str)> = Vec::new();
        for (open, close) in wraps {
            inserts.push((open, "float("));
            inserts.push((close + 1, ")"));
        }
        inserts.sort_by_key(|x| std::cmp::Reverse(x.0));
        let mut line = raw.to_string();
        for (pos, s) in inserts {
            if pos <= line.len() {
                line.insert_str(pos, s);
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Whether `pos` lies inside an `int(...)` cast.
pub(crate) fn inside_int_call(expr: &str, pos: usize) -> bool {
    let bytes = expr.as_bytes();
    let mut stack: Vec<bool> = Vec::new();
    let mut i = 0usize;
    while i < pos && i < bytes.len() {
        match bytes[i] {
            b'(' => {
                let mut k = i;
                while k > 0 && bytes[k - 1].is_ascii_whitespace() {
                    k -= 1;
                }
                let mut w = k;
                while w > 0 && is_ident_char(bytes[w - 1]) {
                    w -= 1;
                }
                stack.push(&expr[w..k] == "int");
            }
            b')' => {
                stack.pop();
            }
            _ => {}
        }
        i += 1;
    }
    stack.iter().any(|&b| b)
}

/// Wrap float-typed identifiers in `int(...)` so they can be used where GLSL
/// requires an integer (typically `for (int i = 0; i < FLOAT_VAR; i++)`).
pub(crate) fn wrap_int_in_expr(expr: &str, floats: &[String]) -> String {
    let bytes = expr.as_bytes();
    let mut out = String::with_capacity(expr.len() + 8);
    let mut i = 0usize;
    while i < bytes.len() {
        if is_ident_start(bytes[i]) && (i == 0 || !is_ident_char(bytes[i - 1])) {
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &expr[start..i];
            if floats.iter().any(|f| f == word) && !inside_int_call(expr, start) {
                let mut k = start;
                while k > 0 && bytes[k - 1].is_ascii_whitespace() {
                    k -= 1;
                }
                let mut w = k;
                while w > 0 && is_ident_char(bytes[w - 1]) {
                    w -= 1;
                }
                if &expr[w..k] == "int" {
                    out.push_str(word);
                } else {
                    out.push_str("int(");
                    out.push_str(word);
                    out.push(')');
                }
            } else {
                out.push_str(word);
            }
            continue;
        }
        let ch = expr[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `for (int i = -iterations; i <= iterations; i++)` where `iterations` is a
/// float: convert the float operands to ints.
pub(crate) fn coerce_for_headers(src: &str, types: &HashMap<String, u8>) -> String {
    let floats: Vec<String> = types
        .iter()
        .filter(|(_, w)| **w == 1)
        .map(|(n, _)| n.clone())
        .collect();
    if floats.is_empty() {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 32);
    for raw in src.lines() {
        let code = strip_line_comment(raw);
        let trimmed = code.trim_start();
        if trimmed.starts_with('#') {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let Some(pos) = trimmed.find("for") else {
            out.push_str(raw);
            out.push('\n');
            continue;
        };
        let after = &trimmed[pos + 3..];
        let after_trimmed = after.trim_start();
        if !after_trimmed.starts_with('(') {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let open_in_trimmed = trimmed.len() - after_trimmed.len();
        let Some(close) = matching_paren(trimmed, open_in_trimmed) else {
            out.push_str(raw);
            out.push('\n');
            continue;
        };
        let header = &trimmed[open_in_trimmed + 1..close];
        let parts = split_top_level(header, ';');
        if parts.len() != 3 {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let init = parts[0].trim();
        if !declares_type(init, "int") {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let loop_var = init
            .split(|c: char| c.is_whitespace() || c == '=')
            .find(|t| !t.is_empty() && !matches!(*t, "int" | "uint"))
            .unwrap_or("")
            .to_string();
        let mut new_init = init.to_string();
        if let Some(eq) = find_assignment(init) {
            let lhs = init[..eq].trim();
            let rhs = init[eq + 1..].trim();
            new_init = format!("{lhs} = {}", wrap_int_in_expr(rhs, &floats));
        }
        let cond = parts[1].trim();
        let mut new_cond = cond.to_string();
        for op in ["<=", ">=", "==", "!=", "<", ">"] {
            if let Some(at) = cond.find(op) {
                let lhs = cond[..at].trim();
                let rhs = cond[at + op.len()..].trim();
                let new_lhs = if lhs == loop_var {
                    lhs.to_string()
                } else {
                    wrap_int_in_expr(lhs, &floats)
                };
                let new_rhs = if rhs == loop_var {
                    rhs.to_string()
                } else {
                    wrap_int_in_expr(rhs, &floats)
                };
                new_cond = format!("{new_lhs} {op} {new_rhs}");
                break;
            }
        }
        let indent = &raw[..raw.len() - raw.trim_start().len()];
        let tail = &trimmed[close + 1..];
        out.push_str(&format!(
            "{indent}for ({new_init}; {new_cond}; {}){tail}",
            parts[2].trim()
        ));
        out.push('\n');
    }
    out
}

/// Column of the `]` matching the `[` at `open`.
pub(crate) fn matching_bracket(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(open) != Some(&b'[') {
        return None;
    }
    let mut depth = 0i32;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

pub(crate) fn atom_is_float(text: &str, types: &HashMap<String, u8>) -> bool {
    let t = text.trim();
    if t.contains('.') {
        return true;
    }
    matches!(types.get(t), Some(1))
}

/// HLSL allows `float % float` (truncating to ints); GLSL ES only defines `%`
/// for integers.  Rewrite float modulo to `mod(a, b)`.
pub(crate) fn coerce_float_modulo(
    src: &str,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
) -> String {
    let mut out = String::with_capacity(src.len() + 32);
    for raw in src.lines() {
        let code = strip_line_comment(raw);
        let trimmed = code.trim_start();
        if trimmed.starts_with('#') || (!code.contains('%') && !code.contains('/')) {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let bytes = code.as_bytes();
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'%' && bytes.get(i + 1) != Some(&b'=') {
                let prev_c = if i == 0 { 0 } else { bytes[i - 1] };
                if prev_c == b'%' {
                    i += 1;
                    continue;
                }
                if let (Some((ls, _, _)), Some((_, re, _))) = (
                    left_atom(code, i, types, funcs),
                    right_atom(code, i, types, funcs),
                ) {
                    let left = &code[ls..i];
                    let right = &code[i + 1..re];
                    if atom_is_float(left, types) || atom_is_float(right, types) {
                        let l = left.trim();
                        let r = right.trim();
                        let rf = if r.contains('.') || matches!(types.get(r), Some(1)) {
                            r.to_string()
                        } else {
                            format!("float({r})")
                        };
                        edits.push((ls, re, format!("mod({l}, {rf})")));
                    }
                }
            } else if bytes[i] == b'/'
                && bytes.get(i + 1) != Some(&b'=')
                && (i == 0 || bytes[i - 1] != b'/')
            {
                if let (Some((ls, _, _)), Some((rs, re, _))) = (
                    left_atom(code, i, types, funcs),
                    right_atom(code, i, types, funcs),
                ) {
                    let left = &code[ls..i];
                    let right = code[rs..re].trim();
                    if atom_is_float(left, types)
                        && !right.is_empty()
                        && right.chars().all(|c| c.is_ascii_digit())
                    {
                        edits.push((rs, re, format!("float({right})")));
                    }
                }
            }
            i += 1;
        }
        if edits.is_empty() {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        edits.sort_by_key(|x| std::cmp::Reverse(x.0));
        let mut line = raw.to_string();
        for (s, e, text) in edits {
            if e <= line.len() {
                line.replace_range(s..e, &text);
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Collect names declared as arrays (`uniform float name[64];`) so their
/// indices can be coerced.
pub(crate) fn array_names(src: &str) -> Vec<String> {
    let mut names = Vec::new();
    for raw in src.lines() {
        let line = strip_line_comment(raw);
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if !is_ident_start(bytes[i]) || (i > 0 && is_ident_char(bytes[i - 1])) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &line[start..i];
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if bytes.get(j) != Some(&b'[') {
                continue;
            }
            // Only declarations (`float name[...]`) introduce arrays; matrix
            // and vector indexing at use sites must not be flattened.
            let mut q = start;
            while q > 0 && bytes[q - 1].is_ascii_whitespace() {
                q -= 1;
            }
            let mut w = q;
            while w > 0 && is_ident_char(bytes[w - 1]) {
                w -= 1;
            }
            let prev_word = &line[w..q];
            if matches!(
                prev_word,
                "float" | "vec2" | "vec3" | "vec4" | "int" | "uint" | "mat3" | "mat4"
            ) && !names.iter().any(|n| n == word)
            {
                names.push(word.to_string());
            }
        }
    }
    names
}

pub(crate) fn int_cast(expr: &str) -> String {
    let t = expr.trim();
    if t.starts_with("int(") {
        t.to_string()
    } else {
        format!("int({t})")
    }
}

/// GLSL requires integer array indices; HLSL truncates floats.  Also flatten
/// double indexing of 1-D arrays, which Workshop shaders use on the audio
/// spectrum uniforms (`arr[i / 4][i % 4]`).
pub(crate) fn coerce_array_indices(src: &str, types: &HashMap<String, u8>) -> String {
    let arrays = array_names(src);
    if arrays.is_empty() {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + 32);
    for raw in src.lines() {
        let code = strip_line_comment(raw);
        let trimmed = code.trim_start();
        if trimmed.starts_with('#') {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let bytes = code.as_bytes();
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        let mut i = 0usize;
        while i < bytes.len() {
            if !is_ident_start(bytes[i]) || (i > 0 && is_ident_char(bytes[i - 1])) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &code[start..i];
            if !arrays.iter().any(|n| n == word) {
                continue;
            }
            // Skip the declaration itself (`float name[64]`).
            let mut q = start;
            while q > 0 && bytes[q - 1].is_ascii_whitespace() {
                q -= 1;
            }
            let mut w = q;
            while w > 0 && is_ident_char(bytes[w - 1]) {
                w -= 1;
            }
            let prev_word = &code[w..q];
            if matches!(
                prev_word,
                "float" | "vec2" | "vec3" | "vec4" | "int" | "uint" | "mat3" | "mat4"
            ) {
                continue;
            }
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if bytes.get(j) != Some(&b'[') {
                continue;
            }
            let Some(close1) = matching_bracket(code, j) else {
                continue;
            };
            let inner1 = &code[j + 1..close1];
            let mut k = close1 + 1;
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if bytes.get(k) == Some(&b'[') {
                let Some(close2) = matching_bracket(code, k) else {
                    continue;
                };
                let inner2 = &code[k + 1..close2];
                let flat = format!("{word}[{} * 4 + {}]", int_cast(inner1), int_cast(inner2));
                edits.push((start, close2 + 1, flat));
                i = close2 + 1;
                continue;
            }
            let needs_int = inner1.contains('.')
                || inner1
                    .split(|c: char| !is_ident_char(c as u8))
                    .any(|tok| matches!(types.get(tok), Some(1)))
                || inner1.contains("mod(");
            if needs_int && !inner1.trim().starts_with("int(") {
                edits.push((start, close1 + 1, format!("{word}[{}]", int_cast(inner1))));
                i = close1 + 1;
            }
        }
        if edits.is_empty() {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        edits.sort_by_key(|x| std::cmp::Reverse(x.0));
        let mut line = raw.to_string();
        for (s, e, text) in edits {
            if e <= line.len() {
                line.replace_range(s..e, &text);
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Width of the return type if `line` starts a function definition.
pub(crate) fn function_def_width(line: &str) -> Option<u8> {
    let t = line.trim_start();
    if t.starts_with("return") || t.starts_with('#') {
        return None;
    }
    let bytes = t.as_bytes();
    let mut i = 0usize;
    if !is_ident_start(bytes.first().copied().unwrap_or(0)) {
        return None;
    }
    while i < bytes.len() && is_ident_char(bytes[i]) {
        i += 1;
    }
    let width = match &t[..i] {
        "float" => 1,
        "vec2" => 2,
        "vec3" => 3,
        "vec4" => 4,
        _ => return None,
    };
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || !is_ident_start(bytes[i]) {
        return None;
    }
    while i < bytes.len() && is_ident_char(bytes[i]) {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if bytes.get(i) == Some(&b'(') {
        Some(width)
    } else {
        None
    }
}

/// Find the nearest preceding declaration of `name` (`vec4 name`, `float
/// name`, ...) before line `from`.  Needed when a name is declared with
/// different types in different functions, which makes the global map
/// ambiguous.
pub(crate) fn declared_width_above(lines: &[&str], name: &str, from: usize) -> Option<u8> {
    for idx in (0..from).rev() {
        let line = strip_line_comment(lines[idx]);
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if !is_ident_start(bytes[i]) || (i > 0 && is_ident_char(bytes[i - 1])) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &line[start..i];
            let width = match word {
                "float" => 1,
                "vec2" => 2,
                "vec3" => 3,
                "vec4" => 4,
                _ => continue,
            };
            let mut k = i;
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            let ns = k;
            while k < bytes.len() && is_ident_char(bytes[k]) {
                k += 1;
            }
            if &line[ns..k] == name {
                return Some(width);
            }
        }
    }
    None
}

pub(crate) fn coerce_return_expr(
    expr: &str,
    ret: u8,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
    ints: &[String],
    lines: &[&str],
    idx: usize,
) -> String {
    let coerced = coerce_expr(expr, ret, types, funcs, ints);
    if coerced != expr {
        return coerced;
    }
    let t = expr.trim();
    if t.is_empty() || !t.bytes().all(is_ident_char) {
        return coerced;
    }
    match declared_width_above(lines, t, idx) {
        Some(w) if w > ret && ret < 4 => {
            format!("({t}).{}", swizzle_for_width(ret))
        }
        Some(1) if ret > 1 => format!("vec{ret}({t})"),
        _ => coerced,
    }
}

/// HLSL truncates on `return vec4` from a `vec3` function; GLSL ES does not.
pub(crate) fn coerce_return_values(
    src: &str,
    types: &HashMap<String, u8>,
    funcs: &HashMap<String, u8>,
    ints: &[String],
) -> String {
    let lines: Vec<&str> = src.lines().collect();
    let mut out = String::with_capacity(src.len() + 32);
    let mut depth = 0i32;
    let mut stack: Vec<u8> = Vec::new();
    let mut pending: Option<u8> = None;
    for (idx, raw) in lines.iter().enumerate() {
        let raw = *raw;
        let code = strip_line_comment(raw);
        let trimmed = code.trim_start();
        if depth == 0 && !trimmed.starts_with('#') {
            if let Some(w) = function_def_width(trimmed) {
                pending = Some(w);
            }
        }
        let mut line = raw.to_string();
        if let Some(rest) = trimmed.strip_prefix("return ") {
            let ret = stack.iter().rev().copied().find(|&w| w > 0).unwrap_or(0);
            if ret > 0 {
                if let Some(semi) = rest.rfind(';') {
                    let expr = rest[..semi].trim();
                    let coerced = coerce_return_expr(expr, ret, types, funcs, ints, &lines, idx);
                    if coerced != expr {
                        let comment = raw.find("//").map(|p| &raw[p..]).unwrap_or("");
                        let indent = &raw[..raw.len() - raw.trim_start().len()];
                        line = format!("{indent}return {coerced};{comment}");
                    }
                }
            }
        }
        for ch in code.chars() {
            match ch {
                '{' => {
                    if depth == 0 {
                        stack.push(pending.take().unwrap_or(0));
                    } else {
                        stack.push(0);
                    }
                    depth += 1;
                }
                '}' if depth > 0 => {
                    depth -= 1;
                    stack.pop();
                }
                _ => {}
            }
        }
        if pending.is_some() && !code.contains('{') && trimmed.ends_with(';') {
            pending = None;
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Convert integer and float scalar conditions (`INVERT ? a : b`, `if (INVERT)`) to booleans.
pub(crate) fn coerce_bool_conditions(
    src: &str,
    int_names: &[String],
    float_scalars: &[String],
) -> String {
    let cond_suffix = |word: &str| -> Option<&'static str> {
        if int_names.iter().any(|n| n == word) {
            Some("!= 0")
        } else if float_scalars.iter().any(|n| n == word) {
            Some("!= 0.0")
        } else {
            None
        }
    };
    let mut out = String::with_capacity(src.len() + 32);
    for raw in src.lines() {
        let code = strip_line_comment(raw);
        if code.trim_start().starts_with('#') {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let mut line = raw.to_string();
        // `if (IDENT)` / `while (IDENT)`
        for kw in ["if", "while"] {
            let mut from = 0usize;
            while let Some(p) = line[from..].find(kw) {
                let at = from + p;
                let after_kw = at + kw.len();
                let mut j = after_kw;
                while j < line.len() && line.as_bytes()[j].is_ascii_whitespace() {
                    j += 1;
                }
                if line.as_bytes().get(j) == Some(&b'(') {
                    if let Some(end) = matching_paren(&line, j) {
                        let inner = line[j + 1..end].trim();
                        if let Some(suffix) = cond_suffix(inner) {
                            let replacement = format!("({inner} {suffix})");
                            line.replace_range(j + 1..end, &replacement);
                        }
                        from = end + 1;
                        continue;
                    }
                }
                from = after_kw;
            }
        }
        // Ternary conditions: `IDENT ? ... : ...`
        if let Some(q) = line.find('?') {
            let mut k = q;
            while k > 0 && line.as_bytes()[k - 1].is_ascii_whitespace() {
                k -= 1;
            }
            let end = k;
            while k > 0 && is_ident_char(line.as_bytes()[k - 1]) {
                k -= 1;
            }
            if k < end {
                let word = &line[k..end];
                if let Some(suffix) = cond_suffix(word) {
                    // The identifier is the condition only when it starts a
                    // statement/expression; `luma > threshold ? a : b` has a
                    // comparison as its condition, and wrapping the operand
                    // would make the comparison `float > bool`.
                    let mut b = k;
                    while b > 0 && line.as_bytes()[b - 1].is_ascii_whitespace() {
                        b -= 1;
                    }
                    let before_ok = if b == 0 {
                        true
                    } else {
                        match line.as_bytes()[b - 1] {
                            b'>' | b'<' | b'+' | b'-' | b'*' | b'/' | b'%' | b'!' => false,
                            b'=' => {
                                !(b >= 2
                                    && matches!(line.as_bytes()[b - 2], b'>' | b'<' | b'!' | b'='))
                            }
                            b'(' | b'&' | b'|' | b',' | b':' | b';' | b'{' | b'}' => true,
                            _ => {
                                let mut w = b;
                                while w > 0 && is_ident_char(line.as_bytes()[w - 1]) {
                                    w -= 1;
                                }
                                matches!(&line[w..b], "return" | "case")
                            }
                        }
                    };
                    if before_ok {
                        line.replace_range(k..end, &format!("({word} {suffix})"));
                    }
                }
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Drop the `in` qualifier from fragment varyings the vertex stage never
/// outputs.
///
/// Desktop GLSL only links fragment inputs that are actually read, so
/// Workshop shaders leave stale declarations behind (chromatic_aberration
/// declares `varying vec4 rValue;` and then shadows it with a local of the
/// same name).  GLSL ES rejects the link regardless, but a plain global
/// variable is legal and - because the declaration is shadowed - never read.
pub(crate) fn demote_unmatched_inputs(vert: &str, frag: &str) -> String {
    let mut outputs: Vec<&str> = Vec::new();
    for raw in vert.lines() {
        let t = raw.trim_start();
        let Some(rest) = t.strip_prefix("out ") else {
            continue;
        };
        let ty = rest.split_whitespace().next().unwrap_or("");
        if !matches!(
            ty,
            "float" | "vec2" | "vec3" | "vec4" | "mat2" | "mat3" | "mat4"
        ) {
            continue;
        }
        let tail = rest[rest.find(ty).unwrap_or(0) + ty.len()..].trim_start();
        for part in tail.split(',') {
            let name = part
                .trim()
                .trim_end_matches(';')
                .split('[')
                .next()
                .unwrap_or("")
                .trim();
            if !name.is_empty() {
                outputs.push(name);
            }
        }
    }
    if outputs.is_empty() {
        return frag.to_string();
    }

    let mut out = String::with_capacity(frag.len());
    for raw in frag.lines() {
        let t = raw.trim_start();
        let Some(rest) = t.strip_prefix("in ") else {
            out.push_str(raw);
            out.push('\n');
            continue;
        };
        let indent = &raw[..raw.len() - t.len()];
        let ty = rest.split_whitespace().next().unwrap_or("");
        if !matches!(
            ty,
            "float" | "vec2" | "vec3" | "vec4" | "mat2" | "mat3" | "mat4"
        ) {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        let tail = rest[rest.find(ty).unwrap_or(0) + ty.len()..].trim_start();
        let mut names = Vec::new();
        for part in tail.split(',') {
            let name = part
                .trim()
                .trim_end_matches(';')
                .split('[')
                .next()
                .unwrap_or("")
                .trim();
            if !name.is_empty() {
                names.push(name);
            }
        }
        let keep = !names.is_empty() && names.iter().all(|n| outputs.contains(n));
        if keep || names.is_empty() {
            out.push_str(raw);
        } else {
            // `in vec4 rValue;` -> `vec4 rValue;`
            let body = t.strip_prefix("in ").unwrap_or(t);
            out.push_str(indent);
            out.push_str(body);
        }
        out.push('\n');
    }
    out
}

/// Make vertex outputs and fragment inputs agree on varying types (WE/HLSL
/// tolerates mismatched vector widths; GLSL ES refuses to link).
pub(crate) fn reconcile_varyings(vert: &str, frag: &str) -> (String, String) {
    let mut vert_out: HashMap<String, u8> = HashMap::new();
    for raw in vert.lines() {
        let t = raw.trim_start();
        if let Some(rest) = t.strip_prefix("out ") {
            let mut words = rest.split_whitespace();
            if let (Some(ty), Some(name)) = (words.next(), words.next()) {
                let w = match ty {
                    "float" => 1,
                    "vec2" => 2,
                    "vec3" => 3,
                    "vec4" => 4,
                    _ => 0,
                };
                if w > 0 {
                    vert_out.insert(name.trim_end_matches(';').to_string(), w);
                }
            }
        }
    }
    let mut frag_in: HashMap<String, u8> = HashMap::new();
    for raw in frag.lines() {
        let t = raw.trim_start();
        if let Some(rest) = t.strip_prefix("in ") {
            let mut words = rest.split_whitespace();
            if let (Some(ty), Some(name)) = (words.next(), words.next()) {
                let w = match ty {
                    "float" => 1,
                    "vec2" => 2,
                    "vec3" => 3,
                    "vec4" => 4,
                    _ => 0,
                };
                if w > 0 {
                    frag_in.insert(name.trim_end_matches(';').to_string(), w);
                }
            }
        }
    }
    let mut replace: HashMap<String, (u8, u8)> = HashMap::new();
    for (name, &vw) in &vert_out {
        if let Some(&fw) = frag_in.get(name) {
            if vw != fw {
                replace.insert(name.clone(), (vw, fw));
            }
        }
    }
    if replace.is_empty() {
        return (vert.to_string(), frag.to_string());
    }
    let name_for = |w: u8| match w {
        1 => "float",
        2 => "vec2",
        3 => "vec3",
        _ => "vec4",
    };
    let mut new_vert = String::with_capacity(vert.len());
    for raw in vert.lines() {
        let t = raw.trim_start();
        if let Some(rest) = t.strip_prefix("out ") {
            let mut words = rest.split_whitespace();
            if let (Some(_ty), Some(name)) = (words.next(), words.next()) {
                let name = name.trim_end_matches(';');
                if let Some(&(_, fw)) = replace.get(name) {
                    let indent = &raw[..raw.len() - t.len()];
                    new_vert.push_str(&format!("{indent}out {} {name};", name_for(fw)));
                    new_vert.push('\n');
                    continue;
                }
            }
        }
        // Drop assignments to components the new type does not have.
        let mut dropped = false;
        for (name, &(_, fw)) in &replace {
            if let Some(rest) = t.strip_prefix(&format!("{name}.")) {
                let sw = &rest[..rest
                    .find(|c: char| {
                        !matches!(
                            c,
                            'x' | 'y' | 'z' | 'w' | 'r' | 'g' | 'b' | 'a' | 's' | 't' | 'p' | 'q'
                        )
                    })
                    .unwrap_or(rest.len())];
                let max_comp = sw
                    .bytes()
                    .filter_map(|c| match c {
                        b'x' | b'r' | b's' => Some(0u8),
                        b'y' | b'g' | b't' => Some(1),
                        b'z' | b'b' | b'p' => Some(2),
                        b'w' | b'a' | b'q' => Some(3),
                        _ => None,
                    })
                    .max();
                if max_comp.is_some_and(|m| m >= fw) {
                    dropped = true;
                }
            }
        }
        if !dropped {
            new_vert.push_str(raw);
            new_vert.push('\n');
        }
    }
    (new_vert, frag.to_string())
}

/// Move `v_TexCoordKernel[49]` (used by `textoutline7x7`) from vertex outputs
/// into the fragment shader so total varying vector count fits GLSL ES limits.
pub(crate) fn lower_large_varying_kernels(vert: &str, frag: &str) -> (String, String) {
    if !vert.contains("out vec2 v_TexCoordKernel[49];")
        || !frag.contains("in vec2 v_TexCoordKernel[49];")
    {
        return (vert.to_string(), frag.to_string());
    }
    let new_vert = vert.replace(
        "out vec2 v_TexCoordKernel[49];",
        "vec2 v_TexCoordKernel[49];",
    );
    let mut extra_decls = String::new();
    if !frag.contains("g_Texture0Resolution") {
        extra_decls.push_str("uniform vec4 g_Texture0Resolution;\n");
    }
    if !frag.contains("g_OutlineWidth") {
        extra_decls.push_str("uniform float g_OutlineWidth;\n");
    }
    let mut new_frag = frag.replace("in vec2 v_TexCoordKernel[49];", extra_decls.trim_end());
    if let Some(pos) = new_frag.find("void main") {
        if let Some(open) = new_frag[pos..].find('{') {
            let at = pos + open + 1;
            let setup = "\n\tvec2 v_TexCoordKernel[49];\n\tvec2 _tk_step = vec2(1.0 / g_Texture0Resolution.z, 1.0 / g_Texture0Resolution.w) * g_OutlineWidth;\n\tint _tk_idx = 0;\n\tfor (int _tk_y = -3; _tk_y <= 3; _tk_y++) {\n\t\tfor (int _tk_x = -3; _tk_x <= 3; _tk_x++) {\n\t\t\tv_TexCoordKernel[_tk_idx++] = v_TexCoord.xy + vec2(float(_tk_x), float(_tk_y)) * _tk_step;\n\t\t}\n\t}\n";
            new_frag.insert_str(at, setup);
        }
    }
    (new_vert, new_frag)
}

/// True if `code` writes to `name` (`name =`, `name.xy =`, `name +=`, etc.).
pub(crate) fn writes_ident(code: &str, name: &str) -> bool {
    let bytes = code.as_bytes();
    let nbytes = name.as_bytes();
    let mut i = 0usize;
    while i + nbytes.len() <= bytes.len() {
        if &bytes[i..i + nbytes.len()] == nbytes
            && (i == 0 || !is_ident_char(bytes[i - 1]))
            && (i + nbytes.len() == bytes.len() || !is_ident_char(bytes[i + nbytes.len()]))
        {
            let mut j = i + nbytes.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'.' {
                let (_, ni) = parse_swizzle_len(code, j);
                j = ni;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
            } else if j < bytes.len() && bytes[j] == b'[' {
                if let Some(close) = bytes[j..].iter().position(|&b| b == b']') {
                    j += close + 1;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                }
            }
            let b0 = bytes.get(j).copied().unwrap_or(0);
            let b1 = bytes.get(j + 1).copied().unwrap_or(0);
            if (b0 == b'=' && b1 != b'=')
                || (matches!(b0, b'+' | b'-' | b'*' | b'/') && b1 == b'=')
                || (b0 == b'+' && b1 == b'+')
                || (b0 == b'-' && b1 == b'-')
            {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Shadow fragment `in` varyings that the shader writes to (valid in HLSL
/// `PS_INPUT`, forbidden in GLSL ES 3.00 where `in` is read-only).
pub(crate) fn make_written_inputs_mutable(frag: &str) -> String {
    let mut candidates: Vec<String> = Vec::new();
    let mut depth = 0i32;
    for raw in frag.lines() {
        let code = strip_line_comment(raw);
        let t = code.trim_start();
        if depth == 0 {
            if let Some(rest) = t.strip_prefix("in ") {
                let mut words = rest.split_whitespace();
                if let (Some(ty), Some(raw_name)) = (words.next(), words.next()) {
                    if matches!(ty, "float" | "vec2" | "vec3" | "vec4")
                        && !raw_name.contains('[')
                        && !raw_name.contains('(')
                    {
                        let name = raw_name.trim_end_matches(';');
                        if !name.is_empty() && !candidates.iter().any(|c| c == name) {
                            candidates.push(name.to_string());
                        }
                    }
                }
            }
        }
        depth += code.matches('{').count() as i32;
        depth -= code.matches('}').count() as i32;
    }
    if candidates.is_empty() {
        return frag.to_string();
    }

    let mut written: Vec<String> = Vec::new();
    let mut depth = 0i32;
    for raw in frag.lines() {
        let code = strip_line_comment(raw);
        let t = code.trim_start();
        if depth > 0 && !t.starts_with('#') {
            for cand in &candidates {
                if !written.iter().any(|w| w == cand) && writes_ident(code, cand) {
                    written.push(cand.clone());
                }
            }
        }
        depth += code.matches('{').count() as i32;
        depth -= code.matches('}').count() as i32;
    }
    if written.is_empty() {
        return frag.to_string();
    }

    let mut out_lines: Vec<String> = Vec::new();
    let mut depth = 0i32;
    for raw in frag.lines() {
        let code = strip_line_comment(raw);
        let t = code.trim_start();
        let mut emitted = false;
        if depth == 0 {
            if let Some(rest) = t.strip_prefix("in ") {
                let mut words = rest.split_whitespace();
                if let (Some(ty), Some(raw_name)) = (words.next(), words.next()) {
                    let name = raw_name.trim_end_matches(';');
                    if written.iter().any(|w| w == name) {
                        let indent = &raw[..raw.len() - raw.trim_start().len()];
                        out_lines.push(raw.to_string());
                        out_lines.push(format!("{indent}{ty} _rw_{name};"));
                        emitted = true;
                    }
                }
            }
        }
        if !emitted {
            let mut line = raw.to_string();
            let is_if_dir = matches!(
                t.split_whitespace().next(),
                Some("#if" | "#elif" | "#ifdef" | "#ifndef" | "#endif" | "#else")
            );
            if !is_if_dir && (depth > 0 || t.starts_with("#define ")) {
                let comment_pos = line.find("//");
                let (head, tail) = match comment_pos {
                    Some(p) => (&line[..p], &line[p..]),
                    None => (line.as_str(), ""),
                };
                let mut new_head = head.to_string();
                for name in &written {
                    new_head = replace_word(&new_head, name, &format!("_rw_{name}"));
                }
                line = format!("{new_head}{tail}");
            }
            out_lines.push(line);
        }
        depth += code.matches('{').count() as i32;
        depth -= code.matches('}').count() as i32;
    }

    let mut out = out_lines.join("\n");
    if let Some(pos) = out.find("void main") {
        if let Some(open) = out[pos..].find('{') {
            let at = pos + open + 1;
            let inits: Vec<String> = written
                .iter()
                .map(|name| format!("_rw_{name} = {name};"))
                .collect();
            out.insert_str(at, &format!("\n\t{}", inits.join("\n\t")));
        }
    }
    out
}

pub(crate) fn uniform_widths(src: &str) -> HashMap<String, u8> {
    let mut map = HashMap::new();
    for raw in src.lines() {
        let t = strip_line_comment(raw).trim_start();
        if let Some(rest) = t.strip_prefix("uniform ") {
            let mut words = rest.split_whitespace();
            if let (Some(ty), Some(raw_name)) = (words.next(), words.next()) {
                let w = match ty {
                    "float" => 1,
                    "vec2" => 2,
                    "vec3" => 3,
                    "vec4" => 4,
                    _ => 0,
                };
                if w > 0 && !raw_name.contains('[') {
                    let name = raw_name.trim_end_matches(';');
                    map.insert(name.to_string(), w);
                }
            }
        }
    }
    map
}

pub(crate) fn promote_uniforms_in_shader(src: &str, updates: &HashMap<String, (u8, u8)>) -> String {
    if updates.is_empty() {
        return src.to_string();
    }
    let type_for = |w: u8| match w {
        1 => "float",
        2 => "vec2",
        3 => "vec3",
        _ => "vec4",
    };
    let mut depth = 0i32;
    let mut out = String::with_capacity(src.len() + 32);
    for raw in src.lines() {
        let code = strip_line_comment(raw);
        let t = code.trim_start();
        let mut handled = false;
        if depth == 0 {
            if let Some(rest) = t.strip_prefix("uniform ") {
                let mut words = rest.split_whitespace();
                if let (Some(_ty), Some(raw_name)) = (words.next(), words.next()) {
                    let name = raw_name.trim_end_matches(';');
                    if let Some(&(_, to_w)) = updates.get(name) {
                        let indent = &raw[..raw.len() - raw.trim_start().len()];
                        out.push_str(&format!("{indent}uniform {} {name};\n", type_for(to_w)));
                        handled = true;
                    }
                }
            }
        }
        if !handled {
            let is_if_dir = matches!(
                t.split_whitespace().next(),
                Some("#if" | "#elif" | "#ifdef" | "#ifndef" | "#endif" | "#else")
            );
            if !is_if_dir && (depth > 0 || t.starts_with("#define ")) {
                let comment_pos = raw.find("//");
                let (head, tail) = match comment_pos {
                    Some(p) => (&raw[..p], &raw[p..]),
                    None => (raw, ""),
                };
                let mut new_head = head.to_string();
                for (name, &(from_w, _)) in updates {
                    let swz = swizzle_for_width(from_w);
                    new_head = replace_word(&new_head, name, &format!("({name}.{swz})"));
                }
                out.push_str(&new_head);
                out.push_str(tail);
                out.push('\n');
            } else {
                out.push_str(raw);
                out.push('\n');
            }
        }
        depth += code.matches('{').count() as i32;
        depth -= code.matches('}').count() as i32;
    }
    out
}

/// Make vertex and fragment uniforms agree when both stages declare the same
/// name with different vector widths (e.g. `frame_builder`'s `u_refResolution`).
pub(crate) fn reconcile_uniforms(vert: &str, frag: &str) -> (String, String) {
    let vu = uniform_widths(vert);
    let fu = uniform_widths(frag);
    let mut v_updates = HashMap::new();
    let mut f_updates = HashMap::new();
    for (name, &vw) in &vu {
        if let Some(&fw) = fu.get(name) {
            if vw > fw {
                f_updates.insert(name.clone(), (fw, vw));
            } else if fw > vw {
                v_updates.insert(name.clone(), (vw, fw));
            }
        }
    }
    (
        promote_uniforms_in_shader(vert, &v_updates),
        promote_uniforms_in_shader(frag, &f_updates),
    )
}

pub(crate) fn replace_word(src: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let is_word_start = is_ident_start(bytes[i]);
        if is_word_start {
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &src[start..i];
            if word == from {
                out.push_str(to);
            } else {
                out.push_str(word);
            }
        } else {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Uniform reflection
// ---------------------------------------------------------------------------
