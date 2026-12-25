use std::fmt;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The user stopped the work. Nobody needs to hear about it.
    Aborted,
    /// Sarvam refused a request.
    Sarvam {
        status: u16,
        message: String,
        request_id: Option<String>,
    },
    Other(String),
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self::Other(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Aborted => "This operation was aborted",
            Self::Sarvam { message, .. } | Self::Other(message) => message,
        })
    }
}

impl std::error::Error for Error {}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Other(error.to_string())
    }
}
