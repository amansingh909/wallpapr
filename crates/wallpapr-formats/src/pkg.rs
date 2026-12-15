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
