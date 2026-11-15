use thiserror::Error;

#[derive(Error, Debug)]
pub enum UpholdError {
    #[error("Database error: {0}")]
    Database(String),

    #[error("Audio engine error: {0}")]
    Audio(String),

    #[error("yt-dlp error: {0}")]
    YtDlp(String),

    #[error("Playlist transfer error: {0}")]
    Transfer(String),

    #[error("Metadata error: {0}")]
    Metadata(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("General error: {0}")]
    General(String),
}

pub type Result<T> = std::result::Result<T, UpholdError>;
