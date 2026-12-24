//! A signed-in IMAP connection.

use std::fmt::Debug;
use std::io::ErrorKind;
use std::time::Duration;

use async_imap::Client;
use async_imap::imap_proto::rfc4315::UidSetMember;
use async_imap::imap_proto::{AttributeValue, Capability, MailboxDatum, Outcome, Response, ResponseCode, Status};
use huangnotes_remote::{RemoteError, Result};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::client::TlsStream;

use super::message::identify;
use super::tls::{encrypt, mismatch};
use super::{MailConfig, Security};
use crate::net::{allowance, is_loopback};

/// How long the server may think before it answers. Proton Mail Bridge fetches
/// and decrypts messages while the client waits.
const PATIENCE: Duration = Duration::from_secs(90);

pub enum Failure {
    /// The connection is gone or out of step. A new one may work.
    Broken,
    /// The server said no, in these words.
    Refused(String),
    Final(RemoteError),
}

/// Where a message is: UIDVALIDITY and UID.
pub type Place = (u32, u32);

pub struct Folder {
    pub validity: u32,
    pub messages: u32,
}

/// A message in the folder.
pub struct Mail {
    pub uid: u32,
    /// Name and size, if it holds an object that isn't about to be deleted.
    pub object: Option<(String, u64)>,
}

pub struct Connection {
    line: Line<TlsStream<TcpStream>>,
    uid_plus: bool,
    /// UIDVALIDITY of the selected folder.
    pub selected: Option<u32>,
}

impl Connection {
    /// Connects and signs in. Also returns the certificate to remember.
    pub async fn open(config: &MailConfig) -> Result<(Self, Option<String>)> {
        let host = config.host.as_str();
        let known = config.certificate.as_deref();
        let stream = dial(host, config.port).await?;
        let (stream, certificate) = match config.security {
            Security::Tls => encrypt(stream, host, known).await?,
            Security::StartTls => encrypt(start_tls(stream, host).await?, host, known).await?,
        };
        let mut line = Line::new(stream);
        if config.security == Security::Tls {
            line.greeting(host).await?;
        }
        let mut connection = Self { line, uid_plus: false, selected: None };
        connection.sign_in(host, config).await?;
        Ok((connection, certificate))
    }

    async fn sign_in(&mut self, host: &str, config: &MailConfig) -> Result<()> {
        let login = [Piece::Text("LOGIN "), quote(&config.user), Piece::Text(" "), quote(&config.password)];
        match self.line.run(&login, PATIENCE, |_| {}).await {
            Ok(_) => {}
            Err(Failure::Refused(reason)) if !reason.starts_with("[UNAVAILABLE]") => {
                return Err(RemoteError::SignedOut(wrong_password(host)));
            }
            Err(_) => return Err(RemoteError::Offline(host.to_owned())),
        }
        let mut uid_plus = false;
        let capability = [Piece::Text("CAPABILITY")];
        let asked = self.line.run(&capability, PATIENCE, |answer| {
            if let Response::Capabilities(all) = answer {
                uid_plus =
                    all.iter().any(|one| matches!(one, Capability::Atom(name) if name.eq_ignore_ascii_case("UIDPLUS")));
            }
        });
        asked.await.map_err(|_| RemoteError::Offline(host.to_owned()))?;
        self.uid_plus = uid_plus;
        Ok(())
    }

    /// Names of the top-level mailboxes and the character that separates levels.
    pub async fn top_level(&mut self) -> Result<Vec<(String, Option<char>)>, Failure> {
        let mut found = Vec::new();
        let command = [Piece::Text("LIST \"\" \"%\"")];
        self.line
            .run(&command, PATIENCE, |answer| {
                if let Response::MailboxData(MailboxDatum::List(mailbox)) = answer {
                    // The last character, because a backslash arrives escaped.
                    let level = mailbox.delimiter.as_deref().and_then(|text| text.chars().last());
                    found.push((mailbox.name.to_string(), level));
                }
            })
            .await?;
        Ok(found)
    }

    pub async fn create(&mut self, folder: &str) -> Result<(), Failure> {
        self.line.run(&[Piece::Text("CREATE "), quote(folder)], PATIENCE, |_| {}).await?;
        Ok(())
    }

    /// Selects the folder. Selecting it again makes messages from other devices
    /// show up.
    pub async fn select(&mut self, folder: &str) -> Result<Folder, Failure> {
        self.selected = None;
        let mut selected = Folder { validity: 0, messages: 0 };
        self.line
            .run(&[Piece::Text("SELECT "), quote(folder)], PATIENCE, |answer| match answer {
                Response::Data { outcome: Outcome { code: Some(ResponseCode::UidValidity(value)), .. }, .. } => {
                    selected.validity = *value
                }
                Response::MailboxData(MailboxDatum::Exists(count)) => selected.messages = *count,
                _ => {}
            })
            .await?;
        self.selected = Some(selected.validity);
        Ok(selected)
    }

    /// What is in a set of UIDs, such as `7:*`.
    pub async fn survey(&mut self, uids: &str) -> Result<Vec<Mail>, Failure> {
        let mut found = Vec::new();
        let command = format!("UID FETCH {uids} (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS (SUBJECT MESSAGE-ID)])");
        self.line
            .run(&[Piece::Text(&command)], PATIENCE, |answer| {
                if let Response::Fetch(_, attributes) = answer {
                    found.extend(describe(attributes));
                }
            })
            .await?;
        Ok(found)
    }

    /// The newest message that holds an object with this name.
    pub async fn find(&mut self, name: &str) -> Result<Option<u32>, Failure> {
        let mut uids = Vec::new();
        self.line
            .run(&[Piece::Text("UID SEARCH SUBJECT "), quote(name)], PATIENCE, |answer| {
                if let Response::MailboxData(MailboxDatum::Search(ids)) = answer {
                    uids.extend(ids.iter().copied());
                }
            })
            .await?;
        if uids.is_empty() {
            return Ok(None);
        }
        // The search also returns names that merely contain this one.
        let mails = self.survey(&set(&uids)).await?;
        let same = |mail: &Mail| mail.object.as_ref().is_some_and(|(found, _)| found == name);
        Ok(mails.iter().filter(|mail| same(mail)).map(|mail| mail.uid).max())
    }

    /// The whole message. `size` is what to expect, for the time limit.
    pub async fn message(&mut self, uid: u32, size: usize) -> Result<Option<Vec<u8>>, Failure> {
        let mut message = None;
        let command = format!("UID FETCH {uid} (UID BODY.PEEK[])");
        self.line
            .run(&[Piece::Text(&command)], PATIENCE + allowance(size * 3 / 2), |answer| {
                if let Response::Fetch(_, attributes) = answer {
                    message = message.take().or_else(|| whole(attributes, uid));
                }
            })
            .await?;
        Ok(message)
    }

    /// Stores a message as read. Returns its place if the server tells.
    pub async fn append(&mut self, folder: &str, message: &[u8]) -> Result<Option<Place>, Failure> {
        let command = [Piece::Text("APPEND "), quote(folder), Piece::Text(" (\\Seen) "), Piece::Literal(message)];
        // Proton Mail Bridge answers when the upload to Proton is through.
        self.line.run(&command, PATIENCE + allowance(message.len()), |_| {}).await
    }

    pub async fn remove(&mut self, uids: &[u32]) -> Result<(), Failure> {
        let uids = set(uids);
        let mark = format!("UID STORE {uids} +FLAGS.SILENT (\\Deleted)");
        self.line.run(&[Piece::Text(&mark)], PATIENCE, |_| {}).await?;
        let expunge = if self.uid_plus { format!("UID EXPUNGE {uids}") } else { "EXPUNGE".to_owned() };
        self.line.run(&[Piece::Text(&expunge)], PATIENCE, |_| {}).await?;
        Ok(())
    }
}

async fn dial(host: &str, port: u16) -> Result<TcpStream> {
    match timeout(allowance(0), TcpStream::connect((host, port))).await {
        Ok(Ok(stream)) => {
            let _ = stream.set_nodelay(true);
            Ok(stream)
        }
        Ok(Err(error)) if error.kind() == ErrorKind::ConnectionRefused && is_loopback(host) => {
            Err(RemoteError::Offline(format!("Proton Mail Bridge on {host}:{port}. It doesn't seem to be running")))
        }
        _ => Err(RemoteError::Offline(host.to_owned())),
    }
}

/// Asks for encryption. Without it nothing else is ever sent.
async fn start_tls(stream: TcpStream, host: &str) -> Result<TcpStream> {
    let mut line = Line::new(stream);
    line.greeting(host).await?;
    match line.run(&[Piece::Text("STARTTLS")], PATIENCE, |_| {}).await {
        // This drops anything that somebody on the way slipped in unencrypted.
        Ok(_) => Ok(line.imap.into_inner()),
        Err(Failure::Broken) => Err(RemoteError::Offline(host.to_owned())),
        Err(_) => Err(RemoteError::Other(format!(
            "{host} doesn't offer an encrypted connection on this port, so HuangNotes didn't sign in."
        ))),
    }
}

fn wrong_password(host: &str) -> String {
    if is_loopback(host) {
        "Proton Mail Bridge refused the user name or the password. Bridge shows its own password \
         for mail apps in its window. It is not the password of your Proton account."
            .to_owned()
    } else {
        format!(
            "{host} refused the user name or the password. Many mail services want an app password \
             here, not the password of the account."
        )
    }
}

fn set(uids: &[u32]) -> String {
    uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

fn describe(attributes: &[AttributeValue<'_>]) -> Option<Mail> {
    let (mut uid, mut size, mut deleted, mut fields) = (None, 0, false, &[][..]);
    for attribute in attributes {
        match attribute {
            AttributeValue::Uid(value) => uid = Some(*value),
            AttributeValue::Rfc822Size(value) => size = u64::from(*value),
            AttributeValue::Flags(flags) => {
                deleted = flags.iter().any(|flag| flag.eq_ignore_ascii_case("\\Deleted"));
            }
            AttributeValue::BodySection { data: Some(data), .. } => fields = data,
            _ => {}
        }
    }
    let object = identify(fields, size).filter(|_| !deleted);
    Some(Mail { uid: uid?, object })
}

fn whole(attributes: &[AttributeValue<'_>], uid: u32) -> Option<Vec<u8>> {
    let ours = attributes.iter().any(|a| matches!(a, AttributeValue::Uid(value) if *value == uid));
    attributes.iter().filter(|_| ours).find_map(|attribute| match attribute {
        AttributeValue::BodySection { section: None, data: Some(data), .. } => Some(data.to_vec()),
        _ => None,
    })
}

/// A piece of a command.
enum Piece<'a> {
    Text(&'a str),
    Quoted(String),
    /// Any bytes. The server has to ask for them.
    Literal(&'a [u8]),
}

fn quote(text: &str) -> Piece<'_> {
    if text.bytes().all(|b| b == b' ' || b.is_ascii_graphic()) {
        Piece::Quoted(format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")))
    } else {
        Piece::Literal(text.as_bytes())
    }
}

enum Reply {
    GoAhead,
    Done(Option<Place>),
}

/// Sends commands and reads answers.
///
/// async-imap only parses here. Its own commands take a refusal, or a connection
/// that closes halfway, for the end of a short answer, which would make objects
/// look deleted. They also write the password to the log.
struct Line<S: AsyncRead + AsyncWrite + Unpin + Debug> {
    imap: Client<S>,
    tag: u32,
}

impl<S: AsyncRead + AsyncWrite + Unpin + Debug + Send> Line<S> {
    fn new(stream: S) -> Self {
        Self { imap: Client::new(stream), tag: 0 }
    }

    async fn greeting(&mut self, host: &str) -> Result<()> {
        match timeout(allowance(0), self.imap.read_response()).await {
            Ok(Ok(Some(answer))) => match answer.parsed() {
                Response::Data { status: Status::Ok, .. } => Ok(()),
                Response::Data { status: Status::Bye, .. } => Err(RemoteError::Offline(host.to_owned())),
                _ => Err(mismatch(host)),
            },
            Ok(Ok(None)) => Err(RemoteError::Offline(host.to_owned())),
            _ => Err(mismatch(host)),
        }
    }

    /// Runs a command to its end. `each` sees every untagged answer.
    async fn run(
        &mut self,
        command: &[Piece<'_>],
        limit: Duration,
        mut each: impl FnMut(&Response<'_>),
    ) -> Result<Option<Place>, Failure> {
        self.tag += 1;
        let tag = format!("h{}", self.tag);
        let mut text = format!("{tag} ");
        for piece in command {
            match piece {
                Piece::Text(part) => text.push_str(part),
                Piece::Quoted(part) => text.push_str(part),
                Piece::Literal(bytes) => {
                    text.push_str(&format!("{{{}}}\r\n", bytes.len()));
                    self.write(text.as_bytes()).await?;
                    if let Reply::Done(_) = self.reply(&tag, limit, &mut each).await? {
                        return Err(Failure::Broken);
                    }
                    self.write(bytes).await?;
                    text.clear();
                }
            }
        }
        text.push_str("\r\n");
        self.write(text.as_bytes()).await?;
        loop {
            if let Reply::Done(place) = self.reply(&tag, limit, &mut each).await? {
                return Ok(place);
            }
        }
    }

    async fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        let stream = self.imap.get_mut();
        let written = timeout(allowance(bytes.len()), async {
            stream.write_all(bytes).await?;
            stream.flush().await
        });
        written.await.ok().and_then(Result::ok).ok_or(Failure::Broken)
    }

    async fn reply(
        &mut self,
        tag: &str,
        limit: Duration,
        each: &mut impl FnMut(&Response<'_>),
    ) -> Result<Reply, Failure> {
        loop {
            let answer = match timeout(limit, self.imap.read_response()).await {
                Ok(Ok(Some(answer))) => answer,
                Ok(Err(error)) if error.kind() == ErrorKind::Other => {
                    return Err(Failure::Final(RemoteError::Other(
                        "The mail server sent an answer that HuangNotes can't read.".into(),
                    )));
                }
                _ => return Err(Failure::Broken),
            };
            match answer.parsed() {
                Response::Continue(_) => return Ok(Reply::GoAhead),
                Response::Done { tag: done, status, outcome } if done.0 == tag => {
                    return match status {
                        Status::Ok => Ok(Reply::Done(outcome.code.as_ref().and_then(place))),
                        _ => Err(Failure::Refused(
                            outcome.information.as_deref().unwrap_or("no reason given").to_owned(),
                        )),
                    };
                }
                other => each(other),
            }
        }
    }
}

fn place(code: &ResponseCode<'_>) -> Option<Place> {
    let ResponseCode::AppendUid(validity, uids) = code else {
        return None;
    };
    match uids.first()? {
        UidSetMember::Uid(uid) => Some((*validity, *uid)),
        UidSetMember::UidRange(range) => Some((*validity, *range.start())),
    }
}
