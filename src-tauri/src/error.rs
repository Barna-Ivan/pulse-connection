use thiserror::Error;

#[derive(Debug, Error)]
pub enum PulseError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl From<PulseError> for String {
    fn from(value: PulseError) -> Self {
        value.to_string()
    }
}

pub type Result<T> = std::result::Result<T, PulseError>;
