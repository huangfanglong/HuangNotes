//! Remotes in places the user already has: a Telegram account, a mailbox, or
//! their own HuangNotes server.

pub mod http;
pub mod mail;
mod net;
pub mod telegram;

pub use http::HttpRemote;
pub use huangnotes_remote::{Limits, Listing, Remote, RemoteError, RemoteObject, Result, valid_name};
pub use mail::{MailConfig, MailRemote, Security};
pub use telegram::{SignIn, TelegramClient, TelegramConfig, TelegramRemote};
