//! A pretend Telegram. It reads the bytes of real requests, answers with bytes
//! of real answers, and keeps to Telegram's rules as far as they matter here.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use grammers_mtsender::{InvocationError, RpcError};
use grammers_tl_types::functions::{InvokeWithoutUpdates, account, auth, channels, messages, upload, users};
use grammers_tl_types::{Deserializable, Identifiable, Serializable, enums, name_for_id, types};
use parking_lot::Mutex;

use super::super::wire::{Failure, Wire};

pub const PHONE: &str = "+44 20 7946 0123";
const PART: usize = 512 << 10;
/// The prime Telegram uses for passwords.
const PRIME: &str = "\
    c71caeb9c6b1c9048e6c522f70f13f73980d40238e3e21c14934d037563d930f48198a0aa7c14058229493d2\
    2530f4dbfa336f6e0ac925139543aed44cce7c3720fd51f69458705ac68cd4fe6b6b13abdc97465129693284\
    54f18faf8c595f642477fe96bb2a941d5bcd1d4ac8cc49880708fa9b378e3c4f3a9060bee67cf9a4a4a69581\
    1051907e162753b56b0f6b410dba74d8a84b2a14b3144e0ef1284754fd17ed950d5965b4b9dd46582db1178d\
    169c6bc465b0d6ff9ca3928fef5b9ae4e418fc15e83ebea0f87fa9ff5eed70050ded2849f47bf959d956850c\
    e929851f0d8115f635b105ee2e4e15d04b2454bf6f4fadf034b10403119cd8e3b92fcc5b";

pub enum Trouble {
    Refuse(i32, &'static str),
    /// The connection breaks. `true` if it was an old one.
    Break(bool),
}

pub struct Post {
    pub id: i32,
    /// Empty for messages without a file.
    pub name: String,
    pub body: Vec<u8>,
    pub centre: i32,
}

pub struct Chat {
    pub id: i64,
    pub title: String,
    pub about: String,
    pub date: i32,
    pub mine: bool,
    pub archived: bool,
    pub expiry: i32,
    pub next: i32,
    pub posts: Vec<Post>,
}

pub struct World {
    pub home: i32,
    /// Data centres that know the account.
    pub signed_in: BTreeSet<i32>,
    pub registered: bool,
    pub by_mail: bool,
    pub has_password: bool,
    pub password_is_wrong: bool,
    pub scanned: bool,
    /// Telegram's documentation leaves open whether a page of messages may begin
    /// with the one it was asked to start from.
    pub offset_counts: bool,
    pub chats: Vec<Chat>,
    next_chat: i64,
    parts: BTreeMap<(i64, i32), Vec<u8>>,
    /// What went wrong, once each, for the next request with this name.
    pub trouble: Vec<(&'static str, Trouble)>,
    /// Data centre and name of every request.
    pub log: Vec<(i32, &'static str)>,
    clock: i32,
}

#[derive(Clone)]
pub struct Pretend(pub Arc<Mutex<World>>);

type Answer = Result<Vec<u8>, (i32, String)>;

fn refuse(code: i32, message: impl Into<String>) -> Answer {
    Err((code, message.into()))
}

/// Puts an object together from its parts, which spares naming every absent
/// field.
macro_rules! build {
    ($kind:ty: $($part:expr),* $(,)?) => {
        Deserializable::from_bytes(
            &[<$kind>::CONSTRUCTOR_ID.to_bytes(), $(Serializable::to_bytes(&$part)),*].concat(),
        )
        .unwrap()
    };
}

impl Pretend {
    /// An account in data centre 5 with no storage channel yet.
    pub fn new() -> Self {
        Pretend(Arc::new(Mutex::new(World {
            home: 5,
            signed_in: BTreeSet::new(),
            registered: true,
            by_mail: false,
            has_password: false,
            password_is_wrong: false,
            scanned: false,
            offset_counts: false,
            chats: Vec::new(),
            next_chat: 1000,
            parts: BTreeMap::new(),
            trouble: Vec::new(),
            log: Vec::new(),
            clock: 1_700_000_000,
        })))
    }

    pub fn with<T>(&self, work: impl FnOnce(&mut World) -> T) -> T {
        work(&mut self.0.lock())
    }

    pub fn trouble(&self, request: &'static str, trouble: Trouble) {
        self.with(|world| world.trouble.push((request, trouble)));
    }

    /// How often a request came in.
    pub fn count(&self, request: &str) -> usize {
        self.with(|world| world.log.iter().filter(|(_, name)| *name == request).count())
    }

    pub fn answer(&self, centre: i32, request: &[u8]) -> Result<Vec<u8>, Failure> {
        let marker = InvokeWithoutUpdates::<()>::CONSTRUCTOR_ID.to_bytes();
        let request = request.strip_prefix(&marker[..]).expect("a request would start updates");
        let id = u32::from_bytes(request).unwrap();
        let name = name_for_id(id);
        let mut world = self.0.lock();
        world.log.push((centre, name));
        let refused = |(error_code, error_message)| {
            let error = types::RpcError { error_code, error_message };
            Failure { error: InvocationError::Rpc(RpcError::from(error)), stale: false }
        };
        if let Some(at) = world.trouble.iter().position(|(request, _)| *request == name) {
            return Err(match world.trouble.remove(at).1 {
                Trouble::Refuse(code, message) => refused((code, message.to_owned())),
                Trouble::Break(stale) => {
                    let error = InvocationError::Io(std::io::ErrorKind::ConnectionReset.into());
                    Failure { error, stale }
                }
            });
        }
        world.execute(centre, id, request).map_err(refused)
    }
}

#[async_trait]
impl Wire for Pretend {
    async fn send(&self, centre: i32, request: &[u8], _: Duration) -> Result<Vec<u8>, Failure> {
        // Lets other requests of the same call overtake this one.
        tokio::task::yield_now().await;
        self.answer(centre, request)
    }
}

impl World {
    pub fn add_chat(&mut self, title: &str, about: &str, mine: bool) -> &mut Chat {
        self.clock += 1;
        let id = self.next_chat;
        self.next_chat += 1;
        let start = Post { id: 1, name: String::new(), body: Vec::new(), centre: 0 };
        self.chats.push(Chat {
            id,
            title: title.into(),
            about: about.into(),
            date: self.clock,
            mine,
            archived: false,
            expiry: 0,
            next: 2,
            posts: vec![start],
        });
        self.chats.last_mut().unwrap()
    }

    fn execute(&mut self, centre: i32, id: u32, request: &[u8]) -> Answer {
        macro_rules! serve {
            ($($kind:ty => $method:ident),* $(,)?) => {
                $(if id == <$kind>::CONSTRUCTOR_ID {
                    return self.$method(centre, <$kind>::from_boxed_bytes(request).unwrap());
                })*
            };
        }
        serve! {
            auth::SendCode => send_code,
            auth::SignIn => sign_in,
            account::GetPassword => get_password,
            auth::CheckPassword => check_password,
            auth::ExportLoginToken => export_token,
            auth::ImportLoginToken => import_token,
            auth::ImportAuthorization => import_authorization,
        }
        if !self.signed_in.contains(&centre) {
            return refuse(401, "AUTH_KEY_UNREGISTERED");
        }
        serve! {
            auth::LogOut => log_out,
            auth::ExportAuthorization => export_authorization,
            users::GetUsers => get_users,
            messages::GetDialogs => get_dialogs,
            messages::GetHistory => get_history,
            messages::SendMedia => send_media,
            messages::SetHistoryTtl => set_expiry,
            channels::CreateChannel => create_channel,
            channels::GetFullChannel => get_channel,
            channels::GetMessages => get_messages,
            channels::DeleteMessages => delete_messages,
            upload::SaveFilePart => save_part,
            upload::SaveBigFilePart => save_big_part,
            upload::GetFile => get_file,
        }
        panic!("nobody should ask for {}", name_for_id(id));
    }

    // Signing in.

    fn send_code(&mut self, centre: i32, request: auth::SendCode) -> Answer {
        assert_eq!((request.api_id, request.phone_number.as_str()), (12345, PHONE));
        if centre != self.home {
            return refuse(303, format!("PHONE_MIGRATE_{}", self.home));
        }
        let kind = if self.by_mail {
            build!(types::auth::SentCodeTypeEmailCode: 0, "a***@example.org".to_owned(), 6)
        } else {
            enums::auth::SentCodeType::App(types::auth::SentCodeTypeApp { length: 5 })
        };
        let phone_code_hash = "h4sh".to_owned();
        let sent = types::auth::SentCode { r#type: kind, phone_code_hash, next_type: None, timeout: None };
        Ok(enums::auth::SentCode::Code(sent).to_bytes())
    }

    fn sign_in(&mut self, centre: i32, request: auth::SignIn) -> Answer {
        assert_eq!((centre, request.phone_code_hash.as_str()), (self.home, "h4sh"));
        let by_mail = request.email_verification.map(|verification| match verification {
            enums::EmailVerification::Code(code) => code.code,
            other => panic!("{other:?}"),
        });
        assert_eq!(by_mail.is_some(), self.by_mail);
        if by_mail.or(request.phone_code).as_deref() != Some("12345") {
            return refuse(400, "PHONE_CODE_INVALID");
        }
        if !self.registered {
            let offer = types::auth::AuthorizationSignUpRequired { terms_of_service: None };
            return Ok(enums::auth::Authorization::SignUpRequired(offer).to_bytes());
        }
        self.admit().map(|done| done.to_bytes())
    }

    /// The account is the user's. All that may be missing is the password.
    fn admit(&mut self) -> Result<enums::auth::Authorization, (i32, String)> {
        if self.has_password {
            return Err((401, "SESSION_PASSWORD_NEEDED".into()));
        }
        self.signed_in.insert(self.home);
        Ok(build!(types::auth::Authorization: 0, user()))
    }

    fn get_password(&mut self, _: i32, _: account::GetPassword) -> Answer {
        let prime = (0..PRIME.len()).step_by(2);
        let prime = prime.map(|i| u8::from_str_radix(&PRIME[i..i + 2], 16).unwrap()).collect();
        let algo = types::PasswordKdfAlgoSha256Sha256Pbkdf2Hmacsha512iter100000Sha256ModPow {
            salt1: vec![1; 40],
            salt2: vec![2; 16],
            g: 3,
            p: prime,
        };
        let password: enums::account::Password = build!(types::account::Password:
            0b1100, // has_password and hint
            enums::PasswordKdfAlgo::from(algo),
            vec![9_u8; 256],
            77_i64,
            "the usual".to_owned(),
            enums::PasswordKdfAlgo::Unknown,
            enums::SecurePasswordKdfAlgo::Unknown,
            vec![3_u8; 256],
        );
        Ok(password.to_bytes())
    }

    fn check_password(&mut self, _: i32, request: auth::CheckPassword) -> Answer {
        let enums::InputCheckPasswordSrp::Srp(proof) = request.password else { panic!() };
        assert_eq!((proof.srp_id, proof.a.len(), proof.m1.len()), (77, 256, 32));
        if self.password_is_wrong {
            return refuse(400, "PASSWORD_HASH_INVALID");
        }
        self.has_password = false;
        self.admit().map(|done| done.to_bytes())
    }

    fn export_token(&mut self, centre: i32, request: auth::ExportLoginToken) -> Answer {
        assert_eq!(request.api_id, 12345);
        let token = vec![0xfb, 0xef, 0xff, centre as u8];
        if !self.scanned {
            let waiting = types::auth::LoginToken { expires: self.clock + 30, token };
            return Ok(enums::auth::LoginToken::Token(waiting).to_bytes());
        }
        if centre != self.home {
            let there = types::auth::LoginTokenMigrateTo { dc_id: self.home, token };
            return Ok(enums::auth::LoginToken::MigrateTo(there).to_bytes());
        }
        self.import_token(centre, auth::ImportLoginToken { token })
    }

    fn import_token(&mut self, centre: i32, _: auth::ImportLoginToken) -> Answer {
        assert_eq!(centre, self.home);
        let authorization = self.admit()?;
        let success = types::auth::LoginTokenSuccess { authorization };
        Ok(enums::auth::LoginToken::Success(success).to_bytes())
    }

    fn log_out(&mut self, _: i32, _: auth::LogOut) -> Answer {
        self.signed_in.clear();
        let out = types::auth::LoggedOut { future_auth_token: None };
        Ok(enums::auth::LoggedOut::from(out).to_bytes())
    }

    fn export_authorization(&mut self, _: i32, request: auth::ExportAuthorization) -> Answer {
        let pass = types::auth::ExportedAuthorization { id: 8, bytes: vec![request.dc_id as u8] };
        Ok(enums::auth::ExportedAuthorization::Authorization(pass).to_bytes())
    }

    fn import_authorization(&mut self, centre: i32, request: auth::ImportAuthorization) -> Answer {
        assert_eq!((request.id, request.bytes), (8, vec![centre as u8]));
        self.signed_in.insert(centre);
        let done: enums::auth::Authorization = build!(types::auth::Authorization: 0, user());
        Ok(done.to_bytes())
    }

    fn get_users(&mut self, _: i32, request: users::GetUsers) -> Answer {
        assert_eq!(request.id, [enums::InputUser::UserSelf]);
        Ok(vec![user()].to_bytes())
    }

    // Chats.

    fn get_dialogs(&mut self, _: i32, request: messages::GetDialogs) -> Answer {
        // Newest first, like in the app.
        let archived = request.folder_id == Some(1);
        let mut chats: Vec<_> = self.chats.iter().filter(|c| c.archived == archived).collect();
        chats.sort_by_key(|chat| std::cmp::Reverse(chat.date));
        let total = chats.len();
        let from = match request.offset_peer {
            enums::InputPeer::Channel(peer) => {
                let last = chats.iter().position(|chat| chat.id == peer.channel_id).unwrap();
                let top = chats[last].posts.last().unwrap().id;
                assert_eq!((request.offset_date, request.offset_id), (chats[last].date, top));
                assert_eq!(peer.access_hash, -peer.channel_id);
                last + 1
            }
            _ => 0,
        };
        // A few fewer than asked for, as if some weren't fit to be shown.
        let page: Vec<_> = chats.into_iter().skip(from).take(request.limit as usize - 3).collect();
        let dialogs = page.iter().map(|chat| {
            let top = chat.posts.last().unwrap().id;
            build!(types::Dialog: 0, peer(chat.id), top, 0, 0, 0, 0, 0, 0, settings())
        });
        let newest = |chat: &&Chat| message(self.clock, chat, chat.posts.last().unwrap());
        let answer = types::messages::DialogsSlice {
            count: total as i32,
            dialogs: dialogs.collect(),
            messages: page.iter().map(newest).collect(),
            chats: page.iter().map(|chat| channel(chat)).collect(),
            users: Vec::new(),
        };
        Ok(enums::messages::Dialogs::Slice(answer).to_bytes())
    }

    fn chat(&mut self, channel: &enums::InputChannel) -> Result<&mut Chat, (i32, String)> {
        let enums::InputChannel::Channel(wanted) = channel else { panic!("{channel:?}") };
        assert_eq!(wanted.access_hash, -wanted.channel_id);
        let chat = self.chats.iter_mut().find(|chat| chat.id == wanted.channel_id);
        chat.ok_or((400, "CHANNEL_INVALID".into()))
    }

    fn chat_of(&mut self, peer: &enums::InputPeer) -> Result<&mut Chat, (i32, String)> {
        let enums::InputPeer::Channel(peer) = peer else { panic!("{peer:?}") };
        let (channel_id, access_hash) = (peer.channel_id, peer.access_hash);
        self.chat(&types::InputChannel { channel_id, access_hash }.into())
    }

    fn create_channel(&mut self, _: i32, request: channels::CreateChannel) -> Answer {
        assert!(request.broadcast && !request.megagroup && request.ttl_period.is_none());
        assert!(request.about.len() <= 255);
        let chat = self.add_chat(&request.title, &request.about, true);
        Ok(updates(Vec::new(), vec![channel(chat)]))
    }

    fn get_channel(&mut self, _: i32, request: channels::GetFullChannel) -> Answer {
        let chat = self.chat(&request.channel)?;
        let photo = enums::Photo::Empty(types::PhotoEmpty { id: 0 });
        let bots = Vec::<enums::BotInfo>::new();
        let flags = if chat.expiry > 0 { 1 << 24 } else { 0 };
        // Left unread if the flag for it isn't set.
        let expiry = chat.expiry;
        let full = build!(types::ChannelFull:
            flags, 0, chat.id, chat.about, 0, 0, 0, photo, settings(), bots, 1, expiry);
        let answer = types::messages::ChatFull { full_chat: full, chats: vec![channel(chat)], users: Vec::new() };
        Ok(enums::messages::ChatFull::Full(answer).to_bytes())
    }

    fn set_expiry(&mut self, _: i32, request: messages::SetHistoryTtl) -> Answer {
        self.chat_of(&request.peer)?.expiry = request.period;
        Ok(updates(Vec::new(), Vec::new()))
    }

    // Messages.

    /// Follows https://core.telegram.org/api/offsets.
    fn get_history(&mut self, _: i32, request: messages::GetHistory) -> Answer {
        let (clock, counts) = (self.clock, self.offset_counts);
        let chat = self.chat_of(&request.peer)?;
        let mut posts: Vec<_> = chat.posts.iter().filter(|p| p.id > request.min_id).collect();
        posts.reverse();
        let newer = |id| id > request.offset_id || id == request.offset_id && !counts;
        let before = posts.iter().take_while(|post| newer(post.id)).count() as i32;
        let from = (before + request.add_offset).max(0) as usize;
        let page = posts.into_iter().skip(from).take(request.limit as usize);
        let page = page.map(|post| message(clock, chat, post)).collect();
        Ok(channel_messages(chat, page))
    }

    fn get_messages(&mut self, _: i32, request: channels::GetMessages) -> Answer {
        let clock = self.clock;
        let chat = self.chat(&request.channel)?;
        let found = request.id.iter().map(|id| {
            let enums::InputMessage::Id(wanted) = id else { panic!("{id:?}") };
            match chat.posts.iter().find(|post| post.id == wanted.id) {
                Some(post) => message(clock, chat, post),
                None => types::MessageEmpty { id: wanted.id, peer_id: None }.into(),
            }
        });
        let found = found.collect();
        Ok(channel_messages(chat, found))
    }

    fn delete_messages(&mut self, _: i32, request: channels::DeleteMessages) -> Answer {
        assert!((1..=100).contains(&request.id.len()));
        let chat = self.chat(&request.channel)?;
        chat.posts.retain(|post| !request.id.contains(&post.id));
        let done = types::messages::AffectedMessages { pts: 1, pts_count: 1 };
        Ok(enums::messages::AffectedMessages::Messages(done).to_bytes())
    }

    fn send_media(&mut self, centre: i32, request: messages::SendMedia) -> Answer {
        assert!(request.silent && request.message.is_empty());
        let enums::InputMedia::UploadedDocument(media) = request.media else { panic!() };
        assert!(media.force_file);
        let (id, parts, big) = match media.file {
            enums::InputFile::File(file) => (file.id, file.parts, false),
            enums::InputFile::Big(file) => (file.id, file.parts, true),
            other => panic!("{other:?}"),
        };
        if parts == 0 {
            return refuse(400, "FILE_PARTS_INVALID");
        }
        let mut body = Vec::new();
        for part in 0..parts {
            let Some(bytes) = self.parts.remove(&(id, part)) else {
                return refuse(400, format!("FILE_PART_{part}_MISSING"));
            };
            assert!(bytes.len() == PART || part == parts - 1);
            body.extend(bytes);
        }
        assert!(!body.is_empty() && big == (body.len() > 10 << 20));
        let [enums::DocumentAttribute::Filename(file)] = media.attributes.as_slice() else { panic!() };
        let name = file.file_name.clone();
        self.clock += 1;
        let clock = self.clock;
        let chat = self.chat_of(&request.peer)?;
        chat.posts.push(Post { id: chat.next, name, body, centre });
        chat.next += 1;
        chat.date = clock;
        let post = chat.posts.last().unwrap();
        let sent = types::UpdateMessageId { id: post.id, random_id: request.random_id };
        let message = message(clock, chat, post);
        let new = types::UpdateNewChannelMessage { message, pts: 1, pts_count: 1 };
        Ok(updates(vec![sent.into(), new.into()], vec![channel(chat)]))
    }

    // Files.

    fn save_part(&mut self, centre: i32, request: upload::SaveFilePart) -> Answer {
        assert!(centre == self.home && request.bytes.len() <= PART);
        self.parts.insert((request.file_id, request.file_part), request.bytes);
        Ok(true.to_bytes())
    }

    fn save_big_part(&mut self, centre: i32, request: upload::SaveBigFilePart) -> Answer {
        let (file_id, file_part) = (request.file_id, request.file_part);
        assert!(file_part < request.file_total_parts);
        self.save_part(centre, upload::SaveFilePart { file_id, file_part, bytes: request.bytes })
    }

    fn get_file(&mut self, centre: i32, request: upload::GetFile) -> Answer {
        let enums::InputFileLocation::InputDocumentFileLocation(file) = request.location else { panic!() };
        assert!(!request.cdn_supported && request.offset % PART as i64 == 0);
        let posts = self.chats.iter().flat_map(|chat| chat.posts.iter().map(move |p| (chat.id, p)));
        let mut posts = posts.filter(|(chat, post)| document_id(*chat, post.id) == file.id);
        let Some((_, post)) = posts.next() else {
            return refuse(400, "FILE_ID_INVALID");
        };
        if file.file_reference != reference(self.clock) {
            return refuse(400, "FILE_REFERENCE_EXPIRED");
        }
        if post.centre != centre {
            return refuse(303, format!("FILE_MIGRATE_{}", post.centre));
        }
        let rest = post.body.get(request.offset as usize..).unwrap_or_default();
        let bytes = rest[..rest.len().min(request.limit as usize)].to_vec();
        let r#type = enums::storage::FileType::FileUnknown;
        let part = types::upload::File { r#type, mtime: 0, bytes };
        Ok(enums::upload::File::File(part).to_bytes())
    }
}

// Objects.

fn user() -> enums::User {
    let names = ("Ann".to_owned(), "Li".to_owned());
    build!(types::User: 0b111 | 1 << 10, 0, 42_i64, 43_i64, names.0, names.1)
}

fn settings() -> enums::PeerNotifySettings {
    build!(types::PeerNotifySettings: 0)
}

fn peer(channel_id: i64) -> enums::Peer {
    types::PeerChannel { channel_id }.into()
}

fn channel(chat: &Chat) -> enums::Chat {
    let creator = if chat.mine { 1 } else { 0 };
    let flags = creator | 1 << 5 | 1 << 13;
    let photo = enums::ChatPhoto::Empty;
    build!(types::Channel: flags, 0, chat.id, -chat.id, chat.title, photo, chat.date)
}

fn document_id(chat: i64, post: i32) -> i64 {
    chat << 32 | i64::from(post)
}

/// Stands for the permission to download a file. The next upload ends it.
fn reference(clock: i32) -> Vec<u8> {
    clock.to_be_bytes().to_vec()
}

fn message(clock: i32, chat: &Chat, post: &Post) -> enums::Message {
    if post.name.is_empty() {
        let title = chat.title.clone();
        let action: enums::MessageAction = types::MessageActionChannelCreate { title }.into();
        return build!(types::MessageService: 1 << 14, post.id, peer(chat.id), chat.date, action);
    }
    let file_name = post.name.clone();
    let file = types::Document {
        id: document_id(chat.id, post.id),
        access_hash: 1,
        file_reference: reference(clock),
        date: chat.date,
        mime_type: "application/octet-stream".into(),
        size: post.body.len() as i64,
        thumbs: None,
        video_thumbs: None,
        dc_id: post.centre,
        attributes: vec![types::DocumentAttributeFilename { file_name }.into()],
    };
    let file: enums::MessageMedia = build!(types::MessageMediaDocument: 1, enums::Document::from(file));
    build!(types::Message:
        1 << 14 | 1 << 9, 0, post.id, peer(chat.id), chat.date, String::new(), file)
}

fn channel_messages(chat: &Chat, messages: Vec<enums::Message>) -> Vec<u8> {
    let answer = types::messages::ChannelMessages {
        inexact: false,
        pts: 1,
        count: chat.posts.len() as i32,
        offset_id_offset: None,
        messages,
        topics: Vec::new(),
        chats: vec![channel(chat)],
        users: Vec::new(),
    };
    enums::messages::Messages::ChannelMessages(answer).to_bytes()
}

fn updates(updates: Vec<enums::Update>, chats: Vec<enums::Chat>) -> Vec<u8> {
    let all = types::Updates { updates, users: Vec::new(), chats, date: 0, seq: 0 };
    enums::Updates::Updates(all).to_bytes()
}
