use huangnotes_remote::RemoteError;

/// Messages reach the user as they are, so each is a plain sentence.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("That note is no longer in the library.")]
    NoSuchNote,
    #[error("Protected notes are locked. Unlock them to go on.")]
    Locked,
    #[error("That password doesn't match.")]
    WrongPassword,
    #[error("That passphrase doesn't match.")]
    WrongPassphrase,
    #[error("{0}")]
    Invalid(String),
    #[error("The library file reported a problem: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("A file couldn't be read or written: {0}")]
    File(#[from] std::io::Error),
    #[error("Part of the library couldn't be read. {0}")]
    Damaged(String),
    #[error("Sync was stopped.")]
    Stopped,
    #[error(transparent)]
    Format(#[from] huangnotes_doc::FormatError),
    #[error(transparent)]
    Remote(#[from] RemoteError),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    /// A stable name the interface can act on.
    pub fn code(&self) -> &'static str {
        match self {
            Error::NoSuchNote => "missing",
            Error::Locked => "locked",
            Error::WrongPassword | Error::WrongPassphrase => "password",
            Error::Invalid(_) | Error::Format(_) => "invalid",
            Error::Database(_) | Error::Damaged(_) => "library",
            Error::File(_) => "file",
            Error::Stopped => "stopped",
            Error::Remote(RemoteError::Offline(_)) => "offline",
            Error::Remote(RemoteError::Wait(_)) => "wait",
            Error::Remote(RemoteError::SignedOut(_)) => "signed-out",
            Error::Remote(_) => "remote",
        }
    }

    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Error::Invalid(message.into())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Damaged(e.to_string())
    }
}
