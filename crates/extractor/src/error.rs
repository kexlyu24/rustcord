#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),
    /// The content genuinely can't be fetched; the string is a user-facing reason.
    #[error("unavailable: {0}")]
    Unavailable(String),
    /// The response shape changed: the extractor needs fixing.
    #[error("parse error: {0}")]
    Parse(String),
    #[error("javascript error: {0}")]
    Js(String),
    #[error("invalid url: {0}")]
    InvalidUrl(String),
}

pub type Result<T> = std::result::Result<T, Error>;
