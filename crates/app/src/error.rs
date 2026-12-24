use huangnotes_remote::RemoteError;
use serde::Serialize;

/// What the interface gets when a command fails: a sentence to show and a
/// code to act on.
#[derive(Clone, Debug, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct CallError {
    pub code: &'static str,
    pub message: String,
}

pub type Result<T, E = CallError> = std::result::Result<T, E>;

impl CallError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self { code: "invalid", message: message.into() }
    }
}

impl From<huangnotes_core::Error> for CallError {
    fn from(e: huangnotes_core::Error) -> Self {
        Self { code: e.code(), message: e.to_string() }
    }
}

impl From<RemoteError> for CallError {
    fn from(e: RemoteError) -> Self {
        huangnotes_core::Error::from(e).into()
    }
}

impl From<std::io::Error> for CallError {
    fn from(e: std::io::Error) -> Self {
        huangnotes_core::Error::from(e).into()
    }
}

impl From<serde_json::Error> for CallError {
    fn from(e: serde_json::Error) -> Self {
        Self { code: "call", message: format!("The request was not understood ({e}).") }
    }
}
