//! Errors from reading wallpaper files.

/// Every error a reader in this crate returns.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    /// A file was not found in any place the lookup tried.
    #[error("{path} not found (looked in: {})", tried.join(", "))]
    Missing { path: String, tried: Vec<String> },
    /// A file exists but its contents are not valid.
    #[error("{file} is corrupt: {reason}")]
    Corrupt { file: String, reason: String },
    /// Reading a file from disk failed.
    #[error("could not read {file}: {source}")]
    Io {
        file: String,
        #[source]
        source: std::io::Error,
    },
    /// A JSON file did not parse.
    #[error("{file} is not valid JSON: {source}")]
    Json {
        file: String,
        #[source]
        source: serde_json::Error,
    },
}

impl FormatError {
    pub(crate) fn corrupt(file: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::Corrupt {
            file: file.into(),
            reason: reason.into(),
        }
    }

    pub(crate) fn io(file: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            file: file.into(),
            source,
        }
    }

    pub(crate) fn json(file: impl Into<String>, source: serde_json::Error) -> Self {
        Self::Json {
            file: file.into(),
            source,
        }
    }
}
