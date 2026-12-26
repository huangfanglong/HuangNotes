//! A mail folder over IMAP. Made for Proton Mail Bridge, works with any server.

mod connection;
mod message;
mod tls;

use std::fmt;

use async_trait::async_trait;
use huangnotes_remote::{Limits, Listing, Remote, RemoteError, RemoteObject, Result, valid_name};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, MutexGuard};

use connection::{Connection, Failure, Folder, Place};
use message::{pack, unpack};

const FOLDER: &str = "HuangNotes";
/// Messages in one delete command.
const BATCH: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Security {
    StartTls,
    Tls,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MailConfig {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub user: String,
    #[serde(skip)]
    pub password: String,
    /// Full name of the mailbox. `None` to look for it.
    pub folder: Option<String>,
    /// SHA-256 of the certificate accepted earlier, hex.
    pub certificate: Option<String>,
}

/// Password left out.
impl fmt::Debug for MailConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MailConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("security", &self.security)
            .field("user", &self.user)
            .field("folder", &self.folder)
            .field("certificate", &self.certificate)
            .finish_non_exhaustive()
    }
}

pub struct MailRemote {
    config: MailConfig,
    folder: String,
    /// The one connection. Empty while it is in use and after it broke.
    connection: Mutex<Option<Connection>>,
}

impl fmt::Debug for MailRemote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MailRemote").field("config", &self.config).finish_non_exhaustive()
    }
}

impl MailRemote {
    /// Signs in, finds or creates the folder, and fills `folder` and
    /// `certificate` in the returned config.
    pub async fn connect(mut config: MailConfig) -> Result<(MailRemote, MailConfig)> {
        config.host = config.host.trim().trim_matches(['[', ']']).to_owned();
        config.user = config.user.trim().to_owned();
        let (mut connection, certificate) = Connection::open(&config).await?;
        let folder =
            settle(&mut connection, config.folder.take()).await.map_err(|failure| explain(&config.host, failure))?;
        config.certificate = certificate;
        config.folder = Some(folder.clone());
        let connection = Mutex::new(Some(connection));
        Ok((MailRemote { config: config.clone(), folder, connection }, config))
    }

    async fn lease(&self) -> Lease<'_> {
        let slot = self.connection.lock().await;
        Lease { config: &self.config, slot, connection: None, fresh: false }
    }

    async fn select(&self, connection: &mut Connection) -> Result<Folder, Failure> {
        connection.select(&self.folder).await.map_err(|failure| match failure {
            Failure::Refused(_) => Failure::Final(RemoteError::Other(format!(
                "The mailbox has no folder {} any more. Set up the mail connection again to start \
                 a new one.",
                self.folder
            ))),
            other => other,
        })
    }

    /// UIDVALIDITY of the folder, which it selects if it isn't yet.
    async fn validity(&self, connection: &mut Connection) -> Result<u32, Failure> {
        match connection.selected {
            Some(validity) => Ok(validity),
            None => Ok(self.select(connection).await?.validity),
        }
    }

    async fn survey(&self, connection: &mut Connection, cursor: Option<Place>) -> Result<Listing, Failure> {
        let Folder { validity, messages } = self.select(connection).await?;
        let after = match cursor {
            Some((known, uid)) if known == validity => uid,
            _ => 0,
        };
        let mut mails = Vec::new();
        if messages > 0 {
            mails = connection.survey(&format!("{}:*", after.saturating_add(1))).await?;
        }
        // If there is nothing new, a server answers with the last message.
        mails.retain(|mail| mail.uid > after);
        mails.sort_by_key(|mail| mail.uid);
        let last = mails.last().map_or(after, |mail| mail.uid);
        let objects = mails.into_iter().filter_map(|mail| {
            let (name, size) = mail.object?;
            Some(RemoteObject { name, locator: format!("{validity}:{}", mail.uid), size })
        });
        Ok(Listing { objects: objects.collect(), cursor: Some(format!("{validity}:{last}")) })
    }

    /// Stores a message. `again` if an earlier attempt broke off, because the
    /// message may have arrived all the same.
    async fn store(
        &self,
        connection: &mut Connection,
        name: &str,
        message: &[u8],
        again: bool,
    ) -> Result<Place, Failure> {
        if again && let Some(place) = self.find(connection, name).await? {
            return Ok(place);
        }
        if let Some(place) = connection.append(&self.folder, message).await? {
            return Ok(place);
        }
        let place = self.find(connection, name).await?;
        place.ok_or_else(|| {
            let reason = format!("The mail server took {name} but doesn't show it.");
            Failure::Final(RemoteError::Other(reason))
        })
    }

    async fn find(&self, connection: &mut Connection, name: &str) -> Result<Option<Place>, Failure> {
        let validity = self.select(connection).await?.validity;
        Ok(connection.find(name).await?.map(|uid| (validity, uid)))
    }

    async fn fetch(&self, connection: &mut Connection, object: &RemoteObject) -> Result<Vec<u8>, Failure> {
        let size = object.size as usize;
        let validity = self.validity(connection).await?;
        if let Some((known, uid)) = position(&object.locator)
            && known == validity
            && let Some(message) = connection.message(uid, size).await?
            && let Ok(body) = unpack(&object.name, &message)
        {
            return Ok(body);
        }
        // Added after the folder was selected, numbered anew, or there may be
        // another copy that isn't damaged.
        let message = match self.find(connection, &object.name).await? {
            Some((_, uid)) => connection.message(uid, size).await?,
            None => None,
        };
        let message = message.ok_or_else(|| RemoteError::Missing(object.name.clone()))?;
        Ok(unpack(&object.name, &message)?)
    }

    async fn remove(&self, connection: &mut Connection, objects: &[RemoteObject]) -> Result<(), Failure> {
        // Afresh, because a server ignores messages that came in after the last
        // time without saying so.
        let validity = self.select(connection).await?.validity;
        let mut uids = Vec::new();
        for object in objects {
            match position(&object.locator) {
                Some((known, uid)) if known == validity => uids.push(uid),
                _ => uids.extend(connection.find(&object.name).await?),
            }
        }
        for batch in uids.chunks(BATCH) {
            connection.remove(batch).await?;
        }
        Ok(())
    }
}

/// The connection, lent to one operation at a time.
///
/// It returns to its slot after a clean finish only. An operation that is
/// cancelled halfway leaves it out of step, and then it is dropped.
struct Lease<'a> {
    config: &'a MailConfig,
    slot: MutexGuard<'a, Option<Connection>>,
    connection: Option<Connection>,
    /// The connection is new, so yet another one won't do better.
    fresh: bool,
}

impl Lease<'_> {
    async fn connection(&mut self) -> Result<&mut Connection> {
        let connection = match self.slot.take() {
            Some(connection) => connection,
            None => {
                self.fresh = true;
                Connection::open(self.config).await?.0
            }
        };
        Ok(self.connection.insert(connection))
    }

    /// Gives the connection back. `None` means that it was an old one and dead,
    /// so the operation has to run once more.
    fn finish<T>(&mut self, result: Result<T, Failure>) -> Option<Result<T>> {
        let connection = self.connection.take();
        match result {
            Err(Failure::Broken) if !self.fresh => return None,
            Err(Failure::Broken) => {}
            _ => *self.slot = connection,
        }
        Some(result.map_err(|failure| explain(&self.config.host, failure)))
    }
}

impl From<RemoteError> for Failure {
    fn from(error: RemoteError) -> Self {
        Failure::Final(error)
    }
}

fn explain(host: &str, failure: Failure) -> RemoteError {
    match failure {
        Failure::Broken => RemoteError::Offline(host.to_owned()),
        Failure::Refused(reason) => RemoteError::Other(format!(
            "The mail server on {host} refused a request: {}.",
            reason.trim_end_matches('.')
        )),
        Failure::Final(error) => error,
    }
}

/// Selects the folder, creates it if need be, and returns its name.
async fn settle(connection: &mut Connection, wanted: Option<String>) -> Result<String, Failure> {
    let names = match wanted {
        Some(name) => vec![name],
        None => candidates(&connection.top_level().await?),
    };
    let mut refusal = Failure::Broken;
    for name in names {
        if connection.select(&name).await.is_ok() {
            return Ok(name);
        }
        match connection.create(&name).await {
            Ok(()) => {
                connection.select(&name).await?;
                return Ok(name);
            }
            Err(failure) => refusal = failure,
        }
    }
    Err(refusal)
}

/// Where the folder may be. Proton Mail keeps the user's folders under `Folders`,
/// and some servers keep everything under the inbox.
fn candidates(top_level: &[(String, Option<char>)]) -> Vec<String> {
    let below = |parent: &str| {
        let (name, level) = top_level.iter().find(|(name, _)| name.eq_ignore_ascii_case(parent))?;
        Some(format!("{name}{}{FOLDER}", (*level)?))
    };
    match below("Folders") {
        Some(name) => vec![name],
        None => [Some(FOLDER.to_owned()), below("INBOX")].into_iter().flatten().collect(),
    }
}

/// Reads `<uidvalidity>:<uid>`.
fn position(text: &str) -> Option<Place> {
    let (validity, uid) = text.split_once(':')?;
    Some((validity.parse().ok()?, uid.parse().ok()?))
}

#[async_trait]
impl Remote for MailRemote {
    fn limits(&self) -> Limits {
        Limits { max_object: 16 << 20, push_interval: 120, poll_interval: 120, settle: 0 }
    }

    async fn list(&self, cursor: Option<&str>) -> Result<Listing> {
        let cursor = cursor.and_then(position);
        let mut lease = self.lease().await;
        loop {
            let result = self.survey(lease.connection().await?, cursor).await;
            if let Some(listing) = lease.finish(result) {
                return listing;
            }
        }
    }

    async fn put(&self, name: &str, body: Vec<u8>) -> Result<RemoteObject> {
        if !valid_name(name) {
            return Err(RemoteError::Other(format!("{name} is not a valid object name.")));
        }
        let message = pack(&self.config.user, name, &body);
        let mut lease = self.lease().await;
        let mut again = false;
        loop {
            let result = self.store(lease.connection().await?, name, &message, again).await;
            if let Some(place) = lease.finish(result) {
                let (validity, uid) = place?;
                let locator = format!("{validity}:{uid}");
                return Ok(RemoteObject { name: name.into(), locator, size: body.len() as u64 });
            }
            again = true;
        }
    }

    async fn get(&self, object: &RemoteObject) -> Result<Vec<u8>> {
        let mut lease = self.lease().await;
        loop {
            let result = self.fetch(lease.connection().await?, object).await;
            if let Some(body) = lease.finish(result) {
                return body;
            }
        }
    }

    async fn delete(&self, objects: &[RemoteObject]) -> Result<()> {
        let mut lease = self.lease().await;
        loop {
            let result = self.remove(lease.connection().await?, objects).await;
            if let Some(done) = lease.finish(result) {
                return done;
            }
        }
    }
}
