//! The storage channel. One object is one message with one document.

use std::fmt;

use async_trait::async_trait;
use futures::{StreamExt, TryStreamExt, stream};
use grammers_mtsender::InvocationError;
use grammers_tl_types::functions::{auth, channels, messages, upload};
use grammers_tl_types::{enums, types};
use huangnotes_remote::{Limits, Listing, Remote, RemoteError, RemoteObject, Result, valid_name};

use super::TelegramClient;
use super::errors::explain;
use super::session::Channel;

const TITLE: &str = "HuangNotes library";
/// Identifies the channel even if the user gives it another title.
const MARKER: &str = "[hn1]";
const ABOUT: &str = "HuangNotes storage. Encrypted. Deleting messages here deletes your notes. [hn1]";

const MAX_OBJECT: usize = 32 << 20;
const PART: usize = 512 << 10;
/// Files up to this size are uploaded with another request than bigger ones.
const SMALL_FILE: usize = 10 << 20;
/// Parts of a file on their way at the same time.
const WORKERS: usize = 4;
/// Most messages or chats that Telegram handles in one request.
const PAGE: i32 = 100;
/// Folder of archived chats.
const ARCHIVE: i32 = 1;

type Outcome<T> = Result<T, InvocationError>;

impl Channel {
    fn peer(self) -> enums::InputPeer {
        types::InputPeerChannel { channel_id: self.id, access_hash: self.access_hash }.into()
    }

    fn input(self) -> enums::InputChannel {
        types::InputChannel { channel_id: self.id, access_hash: self.access_hash }.into()
    }
}

/// A channel that this account created.
struct Own {
    channel: Channel,
    title: String,
    created: i32,
    /// The description. Lists of chats leave it out.
    about: String,
    /// Telegram deletes messages after this many seconds, unless it is 0.
    expiry: i32,
}

/// The storage channel among the user's own ones. The marker counts more than
/// the title. Two devices may each have made one at the same moment, and all of
/// them have to settle on the same, so the oldest wins.
fn pick(channels: Vec<Own>) -> Option<Own> {
    let marked = |own: &Own| own.about.contains(MARKER);
    let ours = channels.into_iter().filter(|own| marked(own) || own.title == TITLE);
    ours.min_by_key(|own| (!marked(own), own.created, own.channel.id))
}

fn own_channel(chat: &enums::Chat) -> Option<Own> {
    let enums::Chat::Channel(chat) = chat else {
        return None;
    };
    let usable = chat.creator && chat.broadcast && !chat.left;
    let channel = Channel { id: chat.id, access_hash: chat.access_hash.filter(|_| usable)? };
    let (title, created) = (chat.title.clone(), chat.date);
    Some(Own { channel, title, created, about: String::new(), expiry: 0 })
}

/// One page of the list of chats: the user's own channels, and where the next
/// page starts.
struct Dialogs {
    own: Vec<Channel>,
    next: Option<(i32, i32, enums::InputPeer)>,
}

/// The answer holds the newest message of every chat. Nothing is taken from it
/// but the number and date that Telegram wants back for the next page.
fn read_dialogs(answer: enums::messages::Dialogs) -> Dialogs {
    use enums::messages::Dialogs as Answer;
    let (dialogs, messages, chats, users) = match answer {
        // Everything at once, so there is no next page to work out.
        Answer::Dialogs(all) => (Vec::new(), Vec::new(), all.chats, Vec::new()),
        Answer::Slice(page) => (page.dialogs, page.messages, page.chats, page.users),
        Answer::NotModified(_) => Default::default(),
    };
    let next = dialogs.iter().rev().find_map(|dialog| {
        let enums::Dialog::Dialog(dialog) = dialog else {
            return None;
        };
        let (peer, top) = (&dialog.peer, dialog.top_message);
        let date = messages.iter().find_map(|message| match message {
            enums::Message::Message(m) if m.id == top && m.peer_id == *peer => Some(m.date),
            enums::Message::Service(m) if m.id == top && m.peer_id == *peer => Some(m.date),
            _ => None,
        })?;
        Some((date, top, input_peer(peer, &chats, &users)?))
    });
    let own = chats.iter().filter_map(own_channel);
    Dialogs { own: own.map(|own| own.channel).collect(), next }
}

fn input_peer(peer: &enums::Peer, chats: &[enums::Chat], users: &[enums::User]) -> Option<enums::InputPeer> {
    match peer {
        enums::Peer::User(peer) => users.iter().find_map(|user| match user {
            enums::User::User(user) if user.id == peer.user_id => {
                let access_hash = user.access_hash.unwrap_or(0);
                Some(types::InputPeerUser { user_id: user.id, access_hash }.into())
            }
            _ => None,
        }),
        enums::Peer::Chat(peer) => Some(types::InputPeerChat { chat_id: peer.chat_id }.into()),
        enums::Peer::Channel(peer) => chats.iter().find_map(|chat| {
            let access_hash = match chat {
                enums::Chat::Channel(chat) if chat.id == peer.channel_id => chat.access_hash?,
                enums::Chat::ChannelForbidden(chat) if chat.id == peer.channel_id => chat.access_hash,
                _ => return None,
            };
            Some(Channel { id: peer.channel_id, access_hash }.peer())
        }),
    }
}

fn messages_in(answer: enums::messages::Messages) -> Vec<enums::Message> {
    use enums::messages::Messages as Answer;
    match answer {
        Answer::Messages(all) => all.messages,
        Answer::Slice(some) => some.messages,
        Answer::ChannelMessages(some) => some.messages,
        Answer::NotModified(_) => Vec::new(),
    }
}

/// Name and document of a message that holds an object.
fn object_in(message: &enums::Message) -> Option<(&str, &types::Document)> {
    let enums::Message::Message(message) = message else {
        return None;
    };
    let Some(enums::MessageMedia::Document(media)) = &message.media else {
        return None;
    };
    let Some(enums::Document::Document(document)) = &media.document else {
        return None;
    };
    let name = document.attributes.iter().find_map(|attribute| match attribute {
        enums::DocumentAttribute::Filename(file) => Some(file.file_name.as_str()),
        _ => None,
    })?;
    valid_name(name).then_some((name, document))
}

fn sent_message(answer: enums::Updates, random_id: i64) -> Option<i32> {
    let updates = match answer {
        enums::Updates::Updates(all) => all.updates,
        enums::Updates::Combined(all) => all.updates,
        _ => return None,
    };
    updates.into_iter().find_map(|update| match update {
        enums::Update::MessageId(sent) if sent.random_id == random_id => Some(sent.id),
        _ => None,
    })
}

fn random_id() -> Outcome<i64> {
    let id = getrandom::u64().map_err(|error| InvocationError::Io(std::io::Error::other(error)))?;
    Ok(id as i64)
}

impl TelegramClient {
    async fn own_channels(&self) -> Outcome<Vec<Own>> {
        let mut found = Vec::new();
        for folder in [None, Some(ARCHIVE)] {
            self.own_channels_in(folder, &mut found).await?;
        }
        let mut inspected = Vec::new();
        for channel in found {
            inspected.extend(self.inspect(channel).await?);
        }
        Ok(inspected)
    }

    async fn own_channels_in(&self, folder: Option<i32>, found: &mut Vec<Channel>) -> Outcome<()> {
        let mut request = messages::GetDialogs {
            exclude_pinned: false,
            folder_id: folder,
            offset_date: 0,
            offset_id: 0,
            offset_peer: enums::InputPeer::Empty,
            limit: PAGE,
            hash: 0,
        };
        // Goes on until a page is empty, because a short one may have others
        // after it. A channel that is missed here would be created again.
        loop {
            let page = read_dialogs(self.ask(&request).await?);
            for channel in page.own {
                if !found.contains(&channel) {
                    found.push(channel);
                }
            }
            match page.next {
                Some((date, id, peer)) if peer != request.offset_peer => {
                    (request.offset_date, request.offset_id, request.offset_peer) = (date, id, peer);
                    // Pinned chats come with the first page, whatever their date.
                    request.exclude_pinned = true;
                }
                _ => return Ok(()),
            }
        }
    }

    /// Looks at one channel. `None` if the account doesn't own it any more.
    async fn inspect(&self, channel: Channel) -> Outcome<Option<Own>> {
        let request = channels::GetFullChannel { channel: channel.input() };
        let answer = match self.ask(&request).await {
            Ok(enums::messages::ChatFull::Full(answer)) => answer,
            Err(error) if error.is("CHANNEL_*") => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut own = answer.chats.iter().filter_map(own_channel);
        let own = own.find(|own| own.channel.id == channel.id);
        Ok(own.map(|own| match answer.full_chat {
            enums::ChatFull::ChannelFull(full) => {
                Own { about: full.about, expiry: full.ttl_period.unwrap_or(0), ..own }
            }
            _ => own,
        }))
    }

    async fn create_channel(&self) -> Outcome<Option<Own>> {
        let request = channels::CreateChannel {
            broadcast: true,
            megagroup: false,
            for_import: false,
            forum: false,
            title: TITLE.into(),
            about: ABOUT.into(),
            geo_point: None,
            address: None,
            ttl_period: None,
        };
        let chats = match self.ask(&request).await? {
            enums::Updates::Updates(all) => all.chats,
            enums::Updates::Combined(all) => all.chats,
            _ => Vec::new(),
        };
        Ok(chats.iter().find_map(own_channel))
    }

    async fn storage_channel(&self) -> Outcome<Option<Own>> {
        let known = self.0.session.lock().channel;
        if let Some(channel) = known
            && let Some(own) = self.inspect(channel).await?
        {
            return Ok(Some(own));
        }
        if let Some(own) = pick(self.own_channels().await?) {
            return Ok(Some(own));
        }
        let created = self.create_channel().await?;
        // Another device may have made one at the same moment.
        let mut all = self.own_channels().await?;
        all.extend(created);
        Ok(pick(all))
    }

    /// Uploads a file that a message can then refer to.
    async fn upload(&self, name: &str, body: &[u8]) -> Outcome<enums::InputFile> {
        let id = random_id()?;
        let parts = body.len().div_ceil(PART) as i32;
        let big = body.len() > SMALL_FILE;
        let saves = body.chunks(PART).zip(0..).map(|(bytes, part)| async move {
            let (size, bytes) = (bytes.len(), bytes.to_vec());
            let saved = if big {
                let part = upload::SaveBigFilePart { file_id: id, file_part: part, file_total_parts: parts, bytes };
                self.ask_in(None, &part, size).await?
            } else {
                let part = upload::SaveFilePart { file_id: id, file_part: part, bytes };
                self.ask_in(None, &part, size).await?
            };
            saved.then_some(()).ok_or(InvocationError::Dropped("a part wasn't saved"))
        });
        // Collected first, or the compiler can't tell that this may change threads.
        let saves: Vec<_> = saves.collect();
        stream::iter(saves).buffer_unordered(WORKERS).try_collect::<()>().await?;
        let name = name.to_owned();
        Ok(if big {
            types::InputFileBig { id, parts, name }.into()
        } else {
            types::InputFile { id, parts, name, md5_checksum: String::new() }.into()
        })
    }

    async fn download(&self, document: &types::Document) -> Outcome<Vec<u8>> {
        let offsets = (0..document.size).step_by(PART);
        let parts = offsets.map(|offset| self.download_part(document, offset));
        stream::iter(parts).buffered(WORKERS).try_concat().await
    }

    async fn download_part(&self, document: &types::Document, offset: i64) -> Outcome<Vec<u8>> {
        let location = types::InputDocumentFileLocation {
            id: document.id,
            access_hash: document.access_hash,
            file_reference: document.file_reference.clone(),
            thumb_size: String::new(),
        };
        let request = upload::GetFile {
            precise: false,
            cdn_supported: false,
            location: location.into(),
            offset,
            limit: PART as i32,
        };
        let mut centre = document.dc_id;
        let (mut moved, mut introduced) = (false, false);
        loop {
            match self.ask_in(Some(centre), &request, PART).await {
                Ok(enums::upload::File::File(file)) => return Ok(file.bytes),
                Ok(enums::upload::File::CdnRedirect(_)) => return Err(InvocationError::InvalidDc),
                Err(InvocationError::Rpc(error)) if error.code == 303 && !moved => {
                    moved = true;
                    centre = error.value.map_or(centre, |value| value as i32);
                }
                Err(error) if error.is("AUTH_KEY_UNREGISTERED") && !introduced => {
                    introduced = true;
                    self.introduce(centre).await?;
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// Makes the account known to a data centre that isn't its own. Files stay
    /// where they were uploaded when Telegram moves an account.
    async fn introduce(&self, centre: i32) -> Outcome<()> {
        let request = auth::ExportAuthorization { dc_id: centre };
        let enums::auth::ExportedAuthorization::Authorization(pass) = self.ask(&request).await?;
        let request = auth::ImportAuthorization { id: pass.id, bytes: pass.bytes };
        self.ask_in(Some(centre), &request, 0).await?;
        Ok(())
    }
}

/// The storage channel of a signed-in account.
#[derive(Clone)]
pub struct TelegramRemote {
    client: TelegramClient,
    channel: Channel,
}

impl fmt::Debug for TelegramRemote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TelegramRemote").field("channel", &self.channel.id).finish_non_exhaustive()
    }
}

impl TelegramRemote {
    pub(super) async fn open(client: TelegramClient) -> Outcome<Self> {
        let own = client.storage_channel().await?;
        let own = own.ok_or(InvocationError::Dropped("the new channel didn't show up"))?;
        let channel = own.channel;
        if own.expiry > 0 {
            // A default that some users set for new chats. Here it would delete
            // their notes.
            let request = messages::SetHistoryTtl { peer: channel.peer(), period: 0 };
            client.ask(&request).await?;
        }
        client.0.session.lock().channel = Some(channel);
        Ok(Self { client, channel })
    }

    /// Message numbers start again in every channel, so locators and cursors
    /// name the channel, too: `<channel>:<message>`.
    fn position(&self, message: i32) -> String {
        format!("{}:{message}", self.channel.id)
    }

    /// The message number, if it is one of this channel.
    fn message_id(&self, position: &str) -> Option<i32> {
        let (channel, message) = position.split_once(':')?;
        (channel.parse() == Ok(self.channel.id)).then(|| message.parse().ok())?
    }

    async fn list_after(&self, mut last: i32) -> Outcome<(Vec<RemoteObject>, i32)> {
        let mut objects = Vec::new();
        loop {
            // The oldest that are newer than `last`. The numbers are right whether
            // or not Telegram counts the message `offset_id` itself.
            let (offset_id, add_offset) = if last == 0 { (1, 1 - PAGE) } else { (last, -PAGE) };
            let request = messages::GetHistory {
                peer: self.channel.peer(),
                offset_id,
                offset_date: 0,
                add_offset,
                limit: PAGE,
                max_id: 0,
                min_id: last,
                hash: 0,
            };
            let mut page = messages_in(self.client.ask(&request).await?);
            page.retain(|message| message.id() > last);
            page.sort_by_key(|message| message.id());
            // A short page doesn't mean the end, only an empty one does.
            let Some(newest) = page.last() else {
                return Ok((objects, last));
            };
            last = newest.id();
            objects.extend(page.iter().filter_map(|message| {
                let (name, document) = object_in(message)?;
                let locator = self.position(message.id());
                Some(RemoteObject { name: name.into(), locator, size: document.size as u64 })
            }));
        }
    }

    async fn send(&self, name: &str, body: &[u8]) -> Outcome<Option<i32>> {
        let media = types::InputMediaUploadedDocument {
            nosound_video: false,
            force_file: true,
            spoiler: false,
            file: self.client.upload(name, body).await?,
            thumb: None,
            mime_type: "application/octet-stream".into(),
            attributes: vec![types::DocumentAttributeFilename { file_name: name.into() }.into()],
            stickers: None,
            video_cover: None,
            video_timestamp: None,
            ttl_seconds: None,
        };
        let random_id = random_id()?;
        let request = messages::SendMedia {
            silent: true,
            background: false,
            clear_draft: false,
            noforwards: false,
            update_stickersets_order: false,
            invert_media: false,
            allow_paid_floodskip: false,
            peer: self.channel.peer(),
            reply_to: None,
            media: media.into(),
            message: String::new(),
            random_id,
            reply_markup: None,
            entities: None,
            schedule_date: None,
            schedule_repeat_period: None,
            send_as: None,
            quick_reply_shortcut: None,
            effect: None,
            allow_paid_stars: None,
            suggested_post: None,
        };
        Ok(sent_message(self.client.ask(&request).await?, random_id))
    }

    /// The message as it is now. The permission to download that comes with it
    /// expires, so an older copy won't do.
    async fn message(&self, id: i32) -> Outcome<Option<enums::Message>> {
        let id = vec![types::InputMessageId { id }.into()];
        let request = channels::GetMessages { channel: self.channel.input(), id };
        Ok(messages_in(self.client.ask(&request).await?).pop())
    }
}

#[async_trait]
impl Remote for TelegramRemote {
    fn limits(&self) -> Limits {
        Limits { max_object: MAX_OBJECT, push_interval: 20, poll_interval: 30, settle: 0 }
    }

    async fn list(&self, cursor: Option<&str>) -> Result<Listing> {
        let last = cursor.and_then(|cursor| self.message_id(cursor)).unwrap_or(0);
        let (objects, last) = self.list_after(last).await.map_err(explain)?;
        Ok(Listing { objects, cursor: Some(self.position(last)) })
    }

    async fn put(&self, name: &str, body: Vec<u8>) -> Result<RemoteObject> {
        if !valid_name(name) {
            return Err(RemoteError::Other(format!("{name} is not a valid object name.")));
        }
        let message = self
            .send(name, &body)
            .await
            .map_err(explain)?
            .ok_or_else(|| RemoteError::Other(format!("Telegram didn't confirm that it stored {name}.")))?;
        Ok(RemoteObject { name: name.into(), locator: self.position(message), size: body.len() as u64 })
    }

    async fn get(&self, object: &RemoteObject) -> Result<Vec<u8>> {
        let missing = || RemoteError::Missing(object.name.clone());
        let id = self.message_id(&object.locator).ok_or_else(missing)?;
        let message = self.message(id).await.map_err(explain)?.ok_or_else(missing)?;
        let (_, document) = object_in(&message).filter(|(name, _)| *name == object.name).ok_or_else(missing)?;
        let body = self.client.download(document).await.map_err(explain)?;
        if body.len() as i64 != document.size {
            return Err(RemoteError::Other(format!("Telegram sent only a part of {}.", object.name)));
        }
        Ok(body)
    }

    async fn delete(&self, objects: &[RemoteObject]) -> Result<()> {
        // What was stored in another channel isn't in this one.
        let ids = objects.iter().filter_map(|object| self.message_id(&object.locator));
        let ids: Vec<_> = ids.collect();
        for batch in ids.chunks(PAGE as usize) {
            let request = channels::DeleteMessages { channel: self.channel.input(), id: batch.to_vec() };
            self.client.ask(&request).await.map_err(explain)?;
        }
        Ok(())
    }
}
