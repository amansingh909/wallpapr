// Ported from kabe crates/wpe-core/src/vfs.rs at d78c5a2 (MIT, see THIRD_PARTY_NOTICES.md), changed for Wallpapr.
//! Wallpaper Engine `.pkg` archives (`PKGV0001` and later).
//!
//! Layout: a length-prefixed version string, an entry count, then per entry
//! a length-prefixed name, an offset and a size. Entry data follows the
//! header; offsets count from the end of the header.

use std::collections::HashMap;
use std::path::Path;

use crate::error::FormatError;
use crate::util::normalize_path;

/// Longest entry name accepted.
const MAX_NAME: usize = 4096;
/// Smallest possible header entry: name length, offset and size.
const MIN_ENTRY: usize = 12;

/// A parsed `.pkg` archive held in memory.
#[derive(Debug, Clone)]
pub struct PkgArchive {
    pub version: String,
    data: Vec<u8>,
    entries: HashMap<String, (usize, usize)>,
    lower: HashMap<String, (usize, usize)>,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    file: &'a str,
}

impl Reader<'_> {
    fn u32(&mut self) -> Result<u32, FormatError> {
        let end = self.pos + 4;
        let b = self.data.get(self.pos..end).ok_or_else(|| {
            FormatError::corrupt(
                self.file,
                format!("ends inside the header at byte {}", self.pos),
            )
        })?;
        self.pos = end;
        Ok(u32::from_le_bytes(b.try_into().unwrap()))
    }

    fn string(&mut self, len: usize) -> Result<String, FormatError> {
        let b = self
            .data
            .get(self.pos..self.pos.saturating_add(len))
            .ok_or_else(|| {
                FormatError::corrupt(
                    self.file,
                    format!("string of {len} bytes runs past the end"),
                )
            })?;
        self.pos += len;
        Ok(String::from_utf8_lossy(b).into_owned())
    }
}

impl PkgArchive {
    /// Reads and parses an archive from disk.
    pub fn open(path: &Path) -> Result<PkgArchive, FormatError> {
        let shown = path.display().to_string();
        let data = std::fs::read(path).map_err(|e| FormatError::io(&shown, e))?;
        Self::parse(data, &shown)
    }

    /// Parses an archive already in memory.
    pub fn from_bytes(data: Vec<u8>) -> Result<PkgArchive, FormatError> {
        Self::parse(data, "pkg archive")
    }

    fn parse(data: Vec<u8>, file: &str) -> Result<PkgArchive, FormatError> {
        let mut r = Reader {
            data: &data,
            pos: 0,
            file,
        };
        let ver_len = r.u32()? as usize;
        if !(4..=64).contains(&ver_len) {
            return Err(FormatError::corrupt(
                file,
                format!("version string length {ver_len}"),
            ));
        }
        let version = r.string(ver_len)?;
        if !version.starts_with("PKGV") {
            return Err(FormatError::corrupt(file, format!("bad magic {version:?}")));
        }
        let count = r.u32()? as usize;
        if count > (data.len() - r.pos) / MIN_ENTRY {
            return Err(FormatError::corrupt(
                file,
                format!("{count} entries cannot fit in {} bytes", data.len()),
            ));
        }
        let mut raw = Vec::with_capacity(count);
        for _ in 0..count {
            let name_len = r.u32()? as usize;
            if name_len > MAX_NAME {
                return Err(FormatError::corrupt(
                    file,
                    format!("entry name of {name_len} bytes"),
                ));
            }
            let name = r.string(name_len)?;
            let off = r.u32()? as usize;
            let size = r.u32()? as usize;
            raw.push((name, off, size));
        }
        let base = r.pos;
        let mut entries = HashMap::with_capacity(count);
        let mut lower = HashMap::with_capacity(count);
        for (name, off, size) in raw {
            let start = base + off;
            if start.checked_add(size).is_none_or(|end| end > data.len()) {
                return Err(FormatError::corrupt(
                    file,
                    format!(
                        "entry {name} ({size} bytes at {start}) runs past the end ({} bytes)",
                        data.len()
                    ),
                ));
            }
            let norm = normalize_path(&name);
            lower.insert(norm.to_ascii_lowercase(), (start, size));
            entries.insert(norm, (start, size));
        }
        Ok(PkgArchive {
            version,
            data,
            entries,
            lower,
        })
    }

    /// An entry's bytes. The path is normalized, and matched without
    /// regard to letter case when there is no exact match.
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        let norm = normalize_path(path);
        let &(start, size) = self
            .entries
            .get(&norm)
            .or_else(|| self.lower.get(&norm.to_ascii_lowercase()))?;
        Some(&self.data[start..start + size])
    }

    /// Every entry name, normalized.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }
}

/// The most entries a package index may list when it is read entry by
/// entry; a bigger index is refused rather than held in memory.
const MAX_INDEX: u64 = 100_000;

/// An entry in a package's table: normalized name, offset and size.
type IndexEntry = (String, u64, u64);

/// The entry table of the archive in `f` (`len` bytes long): where entry
/// data starts, then each entry's normalized name, offset and size. Only
/// the header is read.
fn read_index(
    f: &mut std::fs::File,
    len: u64,
    shown: &str,
) -> Result<(u64, Vec<IndexEntry>), FormatError> {
    use std::io::Read;
    let mut r = std::io::BufReader::new(f);
    let mut pos: u64 = 0;
    let u32_at = |r: &mut std::io::BufReader<&mut std::fs::File>, pos: &mut u64| {
        let mut b = [0u8; 4];
        r.read_exact(&mut b).map_err(|_| {
            FormatError::corrupt(shown, format!("ends inside the header at byte {pos}"))
        })?;
        *pos += 4;
        Ok::<u32, FormatError>(u32::from_le_bytes(b))
    };
    let string = |r: &mut std::io::BufReader<&mut std::fs::File>, pos: &mut u64, n: usize| {
        let mut b = vec![0u8; n];
        r.read_exact(&mut b).map_err(|_| {
            FormatError::corrupt(shown, format!("string of {n} bytes runs past the end"))
        })?;
        *pos += n as u64;
        Ok::<String, FormatError>(String::from_utf8_lossy(&b).into_owned())
    };
    let ver_len = u32_at(&mut r, &mut pos)? as usize;
    if !(4..=64).contains(&ver_len) {
        return Err(FormatError::corrupt(
            shown,
            format!("version string length {ver_len}"),
        ));
    }
    let version = string(&mut r, &mut pos, ver_len)?;
    if !version.starts_with("PKGV") {
        return Err(FormatError::corrupt(
            shown,
            format!("bad magic {version:?}"),
        ));
    }
    let count = u32_at(&mut r, &mut pos)? as u64;
    if count > len.saturating_sub(pos) / MIN_ENTRY as u64 {
        return Err(FormatError::corrupt(
            shown,
            format!("{count} entries cannot fit in {len} bytes"),
        ));
    }
    if count > MAX_INDEX {
        return Err(FormatError::corrupt(
            shown,
            format!("{count} entries is more than {MAX_INDEX}"),
        ));
    }
    // Grown as entries are read, not sized from the count the file claims.
    let mut entries = Vec::new();
    for _ in 0..count {
        let name_len = u32_at(&mut r, &mut pos)? as usize;
        if name_len > MAX_NAME {
            return Err(FormatError::corrupt(
                shown,
                format!("entry name of {name_len} bytes"),
            ));
        }
        let name = normalize_path(&string(&mut r, &mut pos, name_len)?);
        let off = u32_at(&mut r, &mut pos)? as u64;
        let size = u32_at(&mut r, &mut pos)? as u64;
        entries.push((name, off, size));
    }
    Ok((pos, entries))
}

/// The entries `want` picks (by name and size), at most `max`, read with
/// one pass over the index: names and bytes, in index order.
pub fn read_entries(
    path: &Path,
    want: &dyn Fn(&str, u64) -> bool,
    max: usize,
) -> Result<Vec<(String, Vec<u8>)>, FormatError> {
    use std::io::{Read, Seek, SeekFrom};
    let shown = path.display().to_string();
    let io = |e| FormatError::io(&shown, e);
    let mut f = std::fs::File::open(path).map_err(io)?;
    let len = f.metadata().map_err(io)?.len();
    let (base, entries) = read_index(&mut f, len, &shown)?;
    let mut out = Vec::new();
    for (name, off, size) in entries {
        if out.len() >= max {
            break;
        }
        if !want(&name, size) {
            continue;
        }
        let start = base + off;
        if start.checked_add(size).is_none_or(|end| end > len) {
            continue;
        }
        f.seek(SeekFrom::Start(start)).map_err(io)?;
        let mut data = vec![0u8; size as usize];
        f.read_exact(&mut data).map_err(io)?;
        out.push((name, data));
    }
    Ok(out)
}

/// Each entry's normalized name and size, read from the header only.
pub fn entry_names(path: &Path) -> Result<Vec<(String, u64)>, FormatError> {
    let shown = path.display().to_string();
    let mut f = std::fs::File::open(path).map_err(|e| FormatError::io(&shown, e))?;
    let len = f.metadata().map_err(|e| FormatError::io(&shown, e))?.len();
    let (_, entries) = read_index(&mut f, len, &shown)?;
    Ok(entries.into_iter().map(|(n, _, s)| (n, s)).collect())
}

/// One entry of the archive at `path`, read without loading the rest: the
/// header, then only that entry's bytes. The name is matched like
/// [`PkgArchive::get`]: normalized, then without regard to letter case.
/// `Ok(None)` when the archive has no such entry.
pub fn read_entry(path: &Path, name: &str) -> Result<Option<Vec<u8>>, FormatError> {
    use std::io::{Read, Seek, SeekFrom};
    let shown = path.display().to_string();
    let io = |e| FormatError::io(&shown, e);
    let mut f = std::fs::File::open(path).map_err(io)?;
    let len = f.metadata().map_err(io)?.len();
    let (base, entries) = read_index(&mut f, len, &shown)?;
    let want = normalize_path(name);
    let want_lower = want.to_ascii_lowercase();
    let found = entries
        .iter()
        .rev()
        .find(|(n, _, _)| *n == want)
        .or_else(|| {
            entries
                .iter()
                .find(|(n, _, _)| n.to_ascii_lowercase() == want_lower)
        });
    let Some((entry, off, size)) = found else {
        return Ok(None);
    };
    let start = base + off;
    if start.checked_add(*size).is_none_or(|end| end > len) {
        return Err(FormatError::corrupt(
            &shown,
            format!("entry {entry} ({size} bytes at {start}) runs past the end ({len} bytes)"),
        ));
    }
    f.seek(SeekFrom::Start(start)).map_err(io)?;
    let mut data = vec![0u8; *size as usize];
    f.read_exact(&mut data).map_err(io)?;
    Ok(Some(data))
}
