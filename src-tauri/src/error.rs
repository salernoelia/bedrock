use serde::Serialize;

/// The one error the UI sees. Messages are for display; the kind lets the UI react.
#[derive(Debug, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum Error {
    #[error("{0}")]
    Core(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Exists(String),
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    Sync(String),
    #[error("{0}")]
    Calendar(String),
    #[error("{0}")]
    NoDirectory(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<bedrock_core::Error> for Error {
    fn from(e: bedrock_core::Error) -> Self {
        match e {
            bedrock_core::Error::NotFound(m) => Error::NotFound(m),
            bedrock_core::Error::Exists(m) => Error::Exists(format!("already exists: {m}")),
            other => Error::Core(other.to_string()),
        }
    }
}

impl From<bedrock_dav::Error> for Error {
    fn from(e: bedrock_dav::Error) -> Self {
        match e {
            bedrock_dav::Error::Unauthorized => Error::Unauthorized(e.to_string()),
            other => Error::Network(other.to_string()),
        }
    }
}

impl From<bedrock_cal::Error> for Error {
    fn from(e: bedrock_cal::Error) -> Self {
        match e {
            bedrock_cal::Error::Dav(d) => d.into(),
            other => Error::Calendar(other.to_string()),
        }
    }
}

impl From<tauri::Error> for Error {
    fn from(e: tauri::Error) -> Self {
        Error::Other(e.to_string())
    }
}

impl From<keyring_core::Error> for Error {
    fn from(e: keyring_core::Error) -> Self {
        Error::Other(format!("keychain: {e}"))
    }
}
