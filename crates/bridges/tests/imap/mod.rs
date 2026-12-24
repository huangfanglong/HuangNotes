//! A small IMAP server with TLS. It knows the commands the bridge uses, and it
//! can behave like Proton Mail Bridge, like an old server, or badly.

use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;

use mail_parser::{MessageParser, MimeHeaders};
use parking_lot::Mutex;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::crypto::aws_lc_rs::default_provider;
use tokio_rustls::rustls::pki_types::PrivateKeyDer;

pub const USER: &str = "ann@proton.example";
pub const PASSWORD: &str = "br1dge \"pass\\word\"";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    /// The connection closes before the command does anything.
    Before,
    /// The command takes effect, but the connection closes after the first piece
    /// of the answer, or before the answer if it has only one.
    After,
    /// No answer, and the connection stays open.
    Silence,
}

pub struct Stored {
    pub uid: u32,
    pub flags: String,
    pub raw: Vec<u8>,
}

#[derive(Default)]
pub struct Mailbox {
    pub validity: u32,
    pub next: u32,
    pub messages: Vec<Stored>,
}

pub struct Behaviour {
    pub mailboxes: BTreeMap<String, Mailbox>,
    pub level: char,
    /// Creating a mailbox outside this one fails.
    pub root: &'static str,
    pub uid_plus: bool,
    pub start_tls: bool,
    /// Rebuild every message from its parts, as Proton does.
    pub rebuild: bool,
    pub password: String,
    /// Can't check passwords at the moment.
    pub unavailable: bool,
    /// Close the connection at the next command that starts with this.
    pub cut: Option<(&'static str, Cut)>,
    /// Commands as they came in, without tags and literals.
    pub log: Vec<String>,
    /// Connections from before a restart are closed at their next command.
    restarts: usize,
    tls: TlsAcceptor,
}

#[derive(Clone)]
pub struct Server {
    pub port: u16,
    state: Arc<Mutex<Behaviour>>,
}

fn new_identity() -> TlsAcceptor {
    let made = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_owned()]).unwrap();
    let key = PrivateKeyDer::Pkcs8(made.signing_key.serialize_der().into());
    let config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![made.cert.der().clone()], key)
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

impl Server {
    /// A server like Proton Mail Bridge. `tls` turns on TLS from the first byte.
    pub async fn start(tls: bool) -> Server {
        let mut mailboxes = BTreeMap::new();
        for name in ["INBOX", "Folders", "Labels", "Trash"] {
            mailboxes.insert(name.to_owned(), Mailbox { validity: 77, next: 1, messages: vec![] });
        }
        let state = Arc::new(Mutex::new(Behaviour {
            mailboxes,
            level: '/',
            root: "",
            uid_plus: true,
            start_tls: true,
            rebuild: false,
            password: PASSWORD.to_owned(),
            unavailable: false,
            cut: None,
            log: Vec::new(),
            restarts: 0,
            tls: new_identity(),
        }));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Server { port: listener.local_addr().unwrap().port(), state };
        let accepting = server.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let state = accepting.state.clone();
                tokio::spawn(async move { Session::run(stream, state, tls).await });
            }
        });
        server
    }

    /// Looks at the state or changes it.
    pub fn with<T>(&self, work: impl FnOnce(&mut Behaviour) -> T) -> T {
        work(&mut self.state.lock())
    }

    pub fn restart(&self) {
        self.with(|state| state.restarts += 1);
    }

    pub fn change_certificate(&self) {
        self.with(|state| state.tls = new_identity());
    }

    pub fn logged(&self, start: &str) -> usize {
        self.with(|state| state.log.iter().filter(|line| line.starts_with(start)).count())
    }
}

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

struct Session {
    stream: BufReader<Box<dyn Io>>,
    state: Arc<Mutex<Behaviour>>,
    signed_in: bool,
    selected: String,
    /// UIDs the client was told about. New ones appear when it selects again.
    visible: Vec<u32>,
}

struct Command {
    tag: String,
    /// Without the tag. Literals are left out.
    text: String,
    literals: Vec<Vec<u8>>,
}

impl Session {
    async fn run(stream: TcpStream, state: Arc<Mutex<Behaviour>>, tls: bool) -> io::Result<()> {
        let restarts = state.lock().restarts;
        let acceptor = state.lock().tls.clone();
        let mut stream: Box<dyn Io> = Box::new(stream);
        if tls {
            stream = Box::new(acceptor.accept(stream).await?);
        }
        let mut session = Session {
            stream: BufReader::new(stream),
            state,
            signed_in: false,
            selected: String::new(),
            visible: Vec::new(),
        };
        session.stream.write_all(b"* OK [CAPABILITY IMAP4rev1 STARTTLS] hello\r\n").await?;
        session.stream.flush().await?;
        let mut encrypted = tls;
        while let Some(command) = session.read().await? {
            if session.state.lock().restarts != restarts {
                return Ok(());
            }
            let cut = session.state.lock().cut.filter(|(at, _)| command.text.starts_with(at));
            if let Some((_, how)) = cut {
                session.state.lock().cut = None;
                if how == Cut::After {
                    let answer = session.answer(&command, encrypted);
                    if let [first, _, ..] = answer.as_slice() {
                        session.stream.write_all(first).await?;
                    }
                    // Ends the encrypted stream properly, so nothing looks wrong
                    // but the missing rest.
                    session.stream.shutdown().await?;
                }
                if how == Cut::Silence {
                    std::future::pending::<()>().await;
                }
                return Ok(());
            }
            let answer = session.answer(&command, encrypted).concat();
            session.stream.write_all(&answer).await?;
            session.stream.flush().await?;
            if command.text == "STARTTLS" && answer.windows(4).any(|w| w == b" OK ") {
                let plain = session.stream.into_inner();
                session.stream = BufReader::new(Box::new(acceptor.accept(plain).await?));
                encrypted = true;
            }
        }
        Ok(())
    }

    async fn read(&mut self) -> io::Result<Option<Command>> {
        let (mut text, mut literals) = (String::new(), Vec::new());
        loop {
            let mut line = String::new();
            if self.stream.read_line(&mut line).await? == 0 {
                return Ok(None);
            }
            let line = line.trim_end_matches("\r\n");
            let size = line.strip_suffix('}').and_then(|l| l.rsplit_once('{')?.1.parse().ok());
            let Some(size) = size else {
                text.push_str(line);
                break;
            };
            text.push_str(line.rsplit_once('{').unwrap().0);
            self.stream.write_all(b"+ go ahead\r\n").await?;
            self.stream.flush().await?;
            let mut literal = vec![0; size];
            self.stream.read_exact(&mut literal).await?;
            literals.push(literal);
        }
        let (tag, text) = text.split_once(' ').unwrap_or_default();
        self.state.lock().log.push(text.to_owned());
        Ok(Some(Command { tag: tag.to_owned(), text: text.to_owned(), literals }))
    }

    /// The untagged answers and the tagged one, each in a piece of its own.
    fn answer(&mut self, command: &Command, encrypted: bool) -> Vec<Vec<u8>> {
        let state = self.state.clone();
        let mut state = state.lock();
        let mut out = Vec::new();
        let result = self.execute(&mut state, command, encrypted, &mut out);
        let result = result.unwrap_or_else(|no| no);
        out.push(format!("{} {result}\r\n", command.tag).into_bytes());
        out
    }

    fn execute(
        &mut self,
        state: &mut Behaviour,
        command: &Command,
        encrypted: bool,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<String, String> {
        let text = command.text.as_str();
        let strings = strings(command);
        let string = |i: usize| strings.get(i).cloned().unwrap_or_default();
        let done = || Ok("OK done".to_owned());
        let missing = || "NO [TRYCREATE] no such mailbox".to_owned();
        match text.split(' ').next().unwrap() {
            "STARTTLS" if state.start_tls && !encrypted => return done(),
            "STARTTLS" => return Err("BAD unknown command".into()),
            "CAPABILITY" => {
                let more = if state.uid_plus { " UIDPLUS" } else { "" };
                out.push(format!("* CAPABILITY IMAP4rev1{more}\r\n").into());
                return done();
            }
            "LOGIN" => {
                assert!(encrypted, "the password came over an open line");
                if state.unavailable {
                    return Err("NO [UNAVAILABLE] try again later".into());
                }
                self.signed_in = string(0) == USER && string(1) == state.password;
                let answer = if self.signed_in { Ok("OK hi") } else { Err("NO no such user") };
                return answer.map(str::to_owned).map_err(str::to_owned);
            }
            _ if !self.signed_in => return Err("BAD sign in first".into()),
            _ => {}
        }
        if text == "LIST \"\" \"%\"" {
            for name in state.mailboxes.keys().filter(|name| !name.contains(state.level)) {
                out.push(format!("* LIST (\\Unmarked) \"{}\" \"{name}\"\r\n", state.level).into());
            }
            return done();
        }
        if text.starts_with("CREATE ") {
            if !string(0).starts_with(state.root) || state.mailboxes.contains_key(&string(0)) {
                return Err("NO can't create that".into());
            }
            state.mailboxes.insert(string(0), Mailbox { validity: 1000, next: 1, messages: vec![] });
            return done();
        }
        if text.starts_with("SELECT ") {
            self.selected = String::new();
            let mailbox = state.mailboxes.get(&string(0)).ok_or_else(missing)?;
            self.selected = string(0);
            self.visible = mailbox.messages.iter().map(|m| m.uid).collect();
            let (count, validity) = (self.visible.len(), mailbox.validity);
            out.push(format!("* {count} EXISTS\r\n").into());
            out.push(format!("* OK [UIDVALIDITY {validity}] valid\r\n").into());
            return Ok("OK [READ-WRITE] selected".into());
        }
        if text.starts_with("APPEND ") {
            let (rebuild, uid_plus) = (state.rebuild, state.uid_plus);
            let mailbox = state.mailboxes.get_mut(&string(0)).ok_or_else(missing)?;
            let raw = command.literals.last().unwrap();
            let raw = if rebuild { rebuilt(raw) } else { raw.clone() };
            let flags = text.rsplit_once('(').unwrap().1.split(')').next().unwrap().to_owned();
            let uid = mailbox.next;
            mailbox.next += 1;
            mailbox.messages.push(Stored { uid, flags, raw });
            let code = format!("[APPENDUID {} {uid}] ", mailbox.validity);
            return Ok(format!("OK {}stored", if uid_plus { code.as_str() } else { "" }));
        }
        let mailbox = state.mailboxes.get_mut(&self.selected).ok_or("BAD select first")?;
        let messages = &mut mailbox.messages;
        self.visible.retain(|uid| messages.iter().any(|m| m.uid == *uid));
        let visible = &self.visible;
        if let Some(rest) = text.strip_prefix("UID FETCH ") {
            let (set, items) = rest.split_once(' ').unwrap();
            for uid in within(set, visible) {
                let message = messages.iter().find(|m| m.uid == uid).unwrap();
                let place = visible.iter().position(|v| *v == uid).unwrap() + 1;
                let mut piece = format!("* {place} FETCH (UID {uid}").into_bytes();
                if items.contains("FLAGS") {
                    piece.extend(format!(" FLAGS ({})", message.flags).bytes());
                }
                if items.contains("RFC822.SIZE") {
                    piece.extend(format!(" RFC822.SIZE {}", message.raw.len()).bytes());
                }
                let (section, data) = match items.contains("BODY.PEEK[]") {
                    true => ("", message.raw.clone()),
                    false => ("HEADER.FIELDS (SUBJECT MESSAGE-ID)", fields(&message.raw)),
                };
                piece.extend(format!(" BODY[{section}] {{{}}}\r\n", data.len()).bytes());
                piece.extend(data);
                piece.extend(b")\r\n");
                out.push(piece);
            }
            return done();
        }
        if text.starts_with("UID SEARCH SUBJECT ") {
            let hits = visible.iter().filter(|uid| {
                let message = messages.iter().find(|m| m.uid == **uid).unwrap();
                let parsed = MessageParser::default().parse(&message.raw).unwrap();
                parsed.subject().unwrap_or_default().contains(&string(0))
            });
            let hits: String = hits.map(|uid| format!(" {uid}")).collect();
            out.push(format!("* SEARCH{hits}\r\n").into());
            return done();
        }
        if let Some(rest) = text.strip_prefix("UID STORE ") {
            let (set, change) = rest.split_once(' ').unwrap();
            assert_eq!(change, "+FLAGS.SILENT (\\Deleted)");
            for uid in within(set, visible) {
                messages.iter_mut().find(|m| m.uid == uid).unwrap().flags += " \\Deleted";
            }
            return done();
        }
        if let Some(set) = text.strip_prefix("UID EXPUNGE ") {
            if !state.uid_plus {
                return Err("BAD unknown command".into());
            }
            let set = within(set, visible);
            messages.retain(|m| !(m.flags.contains("\\Deleted") && set.contains(&m.uid)));
            return done();
        }
        if text == "EXPUNGE" {
            messages.retain(|m| !m.flags.contains("\\Deleted"));
            return done();
        }
        Err(format!("BAD what is {text}"))
    }
}

/// Quoted strings of a command, or its literals if it has no quoted ones.
fn strings(command: &Command) -> Vec<String> {
    let (mut found, mut current, mut escaped) = (Vec::new(), None::<String>, false);
    for c in command.text.chars() {
        match (&mut current, c) {
            (Some(text), _) if escaped => {
                text.push(c);
                escaped = false;
            }
            (Some(_), '\\') => escaped = true,
            (Some(_), '"') => found.extend(current.take()),
            (Some(text), _) => text.push(c),
            (None, '"') => current = Some(String::new()),
            (None, _) => {}
        }
    }
    let literals = command.literals.iter().map(|l| String::from_utf8_lossy(l).into_owned());
    found.into_iter().chain(literals).collect()
}

fn within(set: &str, visible: &[u32]) -> Vec<u32> {
    let last = visible.last().copied().unwrap_or(0);
    let number = |text: &str| {
        if text == "*" { last } else { text.parse().unwrap() }
    };
    let ranges: Vec<_> = set
        .split(',')
        .map(|part| {
            let (from, to) = part.split_once(':').unwrap_or((part, part));
            let (from, to) = (number(from), number(to));
            from.min(to)..=from.max(to)
        })
        .collect();
    visible.iter().copied().filter(|uid| ranges.iter().any(|r| r.contains(uid))).collect()
}

fn fields(raw: &[u8]) -> Vec<u8> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..end]).replace("\r\n ", " ");
    let wanted = |line: &&str| {
        let line = line.to_ascii_lowercase();
        line.starts_with("subject:") || line.starts_with("message-id:")
    };
    let kept: String = head.split("\r\n").filter(wanted).map(|l| format!("{l}\r\n")).collect();
    (kept + "\r\n").into_bytes()
}

/// Same content, other form: new boundaries, one more level, other line lengths,
/// other header fields, and a file name in two pieces.
fn rebuilt(raw: &[u8]) -> Vec<u8> {
    let message = MessageParser::default().parse(raw).unwrap();
    let text = message.body_text(0).unwrap().replace('=', "=3D").replace(", ", ",=20");
    let file = message.attachments().next().unwrap();
    let name = file.attachment_name().unwrap();
    let (first, second) = name.split_at(name.len() / 2);
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(file.contents());
    let lines: Vec<_> = data.as_bytes().chunks(60).map(|line| std::str::from_utf8(line).unwrap()).collect();
    let mut out = format!(
        "X-Pm-Origin: internal\r\nMime-Version: 1.0\r\n\
         Content-Type: multipart/mixed;\r\n boundary=6b1f0\r\n\
         Message-Id: <0Kz-7@protonmail.internalid>\r\n\
         Subject:\r\n {}\r\n\r\n\
         --6b1f0\r\nContent-Type: multipart/related; boundary=77aa\r\n\r\n\
         --77aa\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Transfer-Encoding: quoted-printable\r\n\r\n{text}\r\n--77aa--\r\n\
         --6b1f0\r\nContent-Transfer-Encoding: base64\r\n\
         Content-Type: application/octet-stream; name={name}\r\n\
         Content-Disposition: attachment;\r\n filename*0={first};\r\n filename*1={second}\r\n\r\n",
        message.subject().unwrap(),
    );
    out.push_str(&lines.join("\r\n"));
    out.push_str("\r\n--6b1f0--\r\n");
    out.into_bytes()
}
