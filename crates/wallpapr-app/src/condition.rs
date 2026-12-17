//! When a wallpaper option shows. Creators write conditions as small
//! script expressions, such as `scene.value !== 'cartoon'` or
//! `showbottom.value > 0`. This reads the forms they use; anything it
//! cannot read counts as true, so an option is never hidden by mistake.

use serde_json::Value;

/// Whether `expr` holds, reading `<key>.value` through `value_of`. Empty or
/// unreadable expressions count as true.
pub fn shown(expr: &str, value_of: &dyn Fn(&str) -> Option<Value>) -> bool {
    // Conditions come from downloaded wallpapers: past these sizes they are
    // not read at all, so a hostile one cannot exhaust the stack.
    if expr.trim().is_empty() || expr.len() > MAX_LEN {
        return true;
    }
    let Some(tokens) = tokens(expr) else {
        return true;
    };
    let mut p = Parser {
        tokens,
        at: 0,
        depth: 0,
        value_of,
    };
    match p.or() {
        Some(v) if p.at == p.tokens.len() => v.truthy(),
        _ => true,
    }
}

/// The longest condition read, in bytes.
const MAX_LEN: usize = 2048;
/// The deepest nesting of `!` and parentheses read.
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Str(String),
    Num(f64),
    Dot,
    Open,
    Close,
    Op(&'static str),
}

/// The expression as tokens; `None` when something cannot be read.
fn tokens(src: &str) -> Option<Vec<Tok>> {
    const OPS: [&str; 11] = [
        "===", "!==", "==", "!=", "<=", ">=", "&&", "||", "<", ">", "!",
    ];
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '\'' || c == '"' {
            let end = chars[i + 1..].iter().position(|&d| d == c)? + i + 1;
            out.push(Tok::Str(chars[i + 1..end].iter().collect()));
            i = end + 1;
        } else if c.is_ascii_digit()
            || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            out.push(Tok::Num(
                chars[start..i].iter().collect::<String>().parse().ok()?,
            ));
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$')
            {
                i += 1;
            }
            out.push(Tok::Ident(chars[start..i].iter().collect()));
        } else if c == '.' {
            out.push(Tok::Dot);
            i += 1;
        } else if c == '(' {
            out.push(Tok::Open);
            i += 1;
        } else if c == ')' {
            out.push(Tok::Close);
            i += 1;
        } else {
            let rest: String = chars[i..chars.len().min(i + 3)].iter().collect();
            let op = OPS.iter().find(|op| rest.starts_with(**op))?;
            out.push(Tok::Op(op));
            i += op.chars().count();
        }
    }
    Some(out)
}

/// A value the way the script language sees it.
#[derive(Debug, Clone, PartialEq)]
enum V {
    Bool(bool),
    Num(f64),
    Str(String),
    Undefined,
}

impl V {
    fn from_json(v: Option<Value>) -> V {
        match v {
            Some(Value::Bool(b)) => V::Bool(b),
            Some(Value::Number(n)) => n.as_f64().map_or(V::Undefined, V::Num),
            Some(Value::String(s)) => V::Str(s),
            _ => V::Undefined,
        }
    }

    fn truthy(&self) -> bool {
        match self {
            V::Bool(b) => *b,
            V::Num(n) => *n != 0.0 && !n.is_nan(),
            V::Str(s) => !s.is_empty(),
            V::Undefined => false,
        }
    }

    fn number(&self) -> f64 {
        match self {
            V::Bool(b) => f64::from(u8::from(*b)),
            V::Num(n) => *n,
            V::Str(s) if s.trim().is_empty() => 0.0,
            V::Str(s) => s.trim().parse().unwrap_or(f64::NAN),
            V::Undefined => f64::NAN,
        }
    }

    fn strict_eq(&self, other: &V) -> bool {
        self == other
    }

    fn loose_eq(&self, other: &V) -> bool {
        match (self, other) {
            (V::Undefined, V::Undefined) => true,
            (V::Undefined, _) | (_, V::Undefined) => false,
            (V::Str(a), V::Str(b)) => a == b,
            _ => self.number() == other.number(),
        }
    }
}

struct Parser<'a> {
    tokens: Vec<Tok>,
    at: usize,
    /// Current nesting of `!` and parentheses.
    depth: usize,
    value_of: &'a dyn Fn(&str) -> Option<Value>,
}

impl Parser<'_> {
    fn peek_op(&self, ops: &[&str]) -> Option<&'static str> {
        match self.tokens.get(self.at) {
            Some(Tok::Op(op)) if ops.contains(op) => Some(op),
            _ => None,
        }
    }

    fn or(&mut self) -> Option<V> {
        let mut v = self.and()?;
        while self.peek_op(&["||"]).is_some() {
            self.at += 1;
            let r = self.and()?;
            v = V::Bool(v.truthy() || r.truthy());
        }
        Some(v)
    }

    fn and(&mut self) -> Option<V> {
        let mut v = self.equality()?;
        while self.peek_op(&["&&"]).is_some() {
            self.at += 1;
            let r = self.equality()?;
            v = V::Bool(v.truthy() && r.truthy());
        }
        Some(v)
    }

    fn equality(&mut self) -> Option<V> {
        let mut v = self.relation()?;
        while let Some(op) = self.peek_op(&["===", "!==", "==", "!="]) {
            self.at += 1;
            let r = self.relation()?;
            v = V::Bool(match op {
                "===" => v.strict_eq(&r),
                "!==" => !v.strict_eq(&r),
                "==" => v.loose_eq(&r),
                _ => !v.loose_eq(&r),
            });
        }
        Some(v)
    }

    fn relation(&mut self) -> Option<V> {
        let mut v = self.unary()?;
        while let Some(op) = self.peek_op(&["<", "<=", ">", ">="]) {
            self.at += 1;
            let r = self.unary()?;
            let holds = match (&v, &r) {
                (V::Str(a), V::Str(b)) => match op {
                    "<" => a < b,
                    "<=" => a <= b,
                    ">" => a > b,
                    _ => a >= b,
                },
                _ => {
                    let (a, b) = (v.number(), r.number());
                    match op {
                        "<" => a < b,
                        "<=" => a <= b,
                        ">" => a > b,
                        _ => a >= b,
                    }
                }
            };
            v = V::Bool(holds);
        }
        Some(v)
    }

    /// Runs `f` one level deeper; `None` past [`MAX_DEPTH`].
    fn nested(&mut self, f: impl FnOnce(&mut Self) -> Option<V>) -> Option<V> {
        if self.depth >= MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let v = f(self);
        self.depth -= 1;
        v
    }

    fn unary(&mut self) -> Option<V> {
        if self.peek_op(&["!"]).is_some() {
            self.at += 1;
            let v = self.nested(|p| p.unary())?;
            return Some(V::Bool(!v.truthy()));
        }
        self.primary()
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.tokens.get(self.at).cloned();
        self.at += 1;
        t
    }

    fn primary(&mut self) -> Option<V> {
        match self.next()? {
            Tok::Open => {
                let v = self.nested(|p| p.or())?;
                (self.next()? == Tok::Close).then_some(v)
            }
            Tok::Str(s) => Some(V::Str(s)),
            Tok::Num(n) => Some(V::Num(n)),
            Tok::Ident(id) if id == "true" => Some(V::Bool(true)),
            Tok::Ident(id) if id == "false" => Some(V::Bool(false)),
            Tok::Ident(key) => {
                (self.next()? == Tok::Dot).then_some(())?;
                (self.next()? == Tok::Ident("value".into())).then_some(())?;
                let v = V::from_json((self.value_of)(&key));
                if self.tokens.get(self.at) != Some(&Tok::Dot) {
                    return Some(v);
                }
                self.at += 1;
                let Tok::Ident(method) = self.next()? else {
                    return None;
                };
                (self.next()? == Tok::Open).then_some(())?;
                let Tok::Str(arg) = self.next()? else {
                    return None;
                };
                (self.next()? == Tok::Close).then_some(())?;
                let V::Str(text) = v else {
                    return None;
                };
                match method.as_str() {
                    "startsWith" => Some(V::Bool(text.starts_with(&arg))),
                    "endsWith" => Some(V::Bool(text.ends_with(&arg))),
                    "includes" => Some(V::Bool(text.contains(&arg))),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn values(key: &str) -> Option<Value> {
        match key {
            "scene" => Some(json!("ram")),
            "showbottom" => Some(json!(2)),
            "style" => Some(json!("1")),
            "effect" => Some(json!("bluepulse")),
            "rainbowscheme" => Some(json!(false)),
            "pulseanimation" => Some(json!("static")),
            "zero" => Some(json!(0.0)),
            _ => None,
        }
    }

    #[test]
    fn reads_the_forms_creators_use() {
        let v = &values;
        assert!(!shown("rainbowscheme.value", v));
        assert!(shown("!rainbowscheme.value", v));
        assert!(shown("showbottom.value > 0", v));
        assert!(!shown("showbottom.value <= 1", v));
        assert!(shown("style.value=='1'", v));
        assert!(
            shown("style.value == 1", v),
            "loose equality compares numbers"
        );
        assert!(!shown("style.value === 1", v), "strict equality does not");
        assert!(!shown(
            "scene.value !== 'cartoon' && scene.value !== 'ram'",
            v
        ));
        assert!(shown(
            "scene.value === 'cartoon' || scene.value === \"ram\"",
            v
        ));
        assert!(shown(
            "effect.value.endsWith('pulse') === true && pulseanimation.value === 'static'",
            v
        ));
        assert!(shown("effect.value.startsWith('rainbow') === false", v));
        assert!(shown("effect.value.includes('lue')", v));
        assert!(shown("(style.value == 1) && !(zero.value)", v));
    }

    #[test]
    fn missing_values_are_falsy() {
        assert!(!shown("missing.value", &values));
        assert!(shown("missing.value != 'x'", &values));
    }

    #[test]
    fn deep_or_huge_conditions_show_the_option() {
        let v = &values;
        assert!(
            shown(&format!("{}style.value", "!".repeat(1000)), v),
            "too deep"
        );
        assert!(shown(
            &format!("{}style.value{}", "(".repeat(1000), ")".repeat(1000)),
            v
        ));
        assert!(shown(&"(".repeat(200_000), v), "too long");
        assert!(
            !shown(&format!("{}style.value", "!".repeat(3)), v),
            "shallow still read"
        );
    }

    #[test]
    fn unreadable_conditions_show_the_option() {
        let v = &values;
        assert!(shown("", v));
        assert!(shown("   ", v));
        assert!(shown("(style.value == 1) || nope(", v));
        assert!(
            shown("scene.value.toUpperCase() == 'RAM'", v),
            "unknown method"
        );
        assert!(shown("style.value = 1", v), "assignment is not a condition");
        assert!(shown("'unterminated", v));
    }
}
