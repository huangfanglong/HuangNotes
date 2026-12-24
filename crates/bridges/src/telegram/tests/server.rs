//! Telegram's end of a connection: MTProto 2.0 as described at
//! https://core.telegram.org/mtproto/description, as far as a client notices.
//! It can't make keys, because that takes Telegram's private key.

use std::io;
use std::sync::Arc;

use grammers_crypto::AuthKey;
use grammers_crypto::aes::{ige_decrypt, ige_encrypt};
use grammers_mtproto::DequeBuffer;
use grammers_mtproto::transport::{Error, Full, Transport};
use grammers_mtsender::InvocationError;
use grammers_tl_types::functions::{GetFutureSalts, InitConnection, InvokeWithLayer, InvokeWithoutUpdates};
use grammers_tl_types::{Cursor, Deserializable, Identifiable, LAYER, RawVec, Serializable, enums, types};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

use super::super::session::Key;
use super::world::Pretend;

const CONTAINER: u32 = 0x73f1f8dc;
const RPC_RESULT: u32 = 0xf35c6d01;
const SALT: i64 = 0x5a17;

/// The connections that a data centre took so far. Aborting them is what a
/// router does that forgot about them.
pub type Connections = Arc<Mutex<JoinSet<io::Result<()>>>>;

/// Opens a data centre for clients that have `key`. Returns its address, too.
pub async fn open(centre: i32, key: Key, telegram: Pretend) -> (std::net::SocketAddrV4, Connections) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string().parse().unwrap();
    let connections = Connections::default();
    let taken = connections.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let connection = Connection {
                stream,
                framing: Full::new(),
                key,
                centre,
                telegram: telegram.clone(),
                session: 0,
                sent: 0,
                greeted: false,
            };
            taken.lock().spawn(connection.run());
        }
    });
    (address, connections)
}

struct Connection {
    stream: TcpStream,
    framing: Full,
    key: Key,
    centre: i32,
    telegram: Pretend,
    session: i64,
    sent: i64,
    greeted: bool,
}

impl Connection {
    async fn run(mut self) -> io::Result<()> {
        let mut buffer = Vec::new();
        loop {
            let frame = match self.framing.unpack(&mut buffer) {
                Ok(frame) => frame,
                Err(Error::MissingBytes) => {
                    if self.stream.read_buf(&mut buffer).await? == 0 {
                        return Ok(());
                    }
                    continue;
                }
                Err(error) => panic!("{error}"),
            };
            let packet = buffer[frame.data_range].to_vec();
            buffer.drain(..frame.next_offset);
            if packet[..8] != AuthKey::from_bytes(self.key).key_id() {
                // How Telegram says that it doesn't know a key.
                return self.stream.write_all(&(-404_i32).to_le_bytes()).await;
            }
            for answer in self.handle(&packet) {
                self.send(answer).await?;
            }
        }
    }

    /// Decrypts a packet and returns the messages to answer with.
    fn handle(&mut self, packet: &[u8]) -> Vec<Vec<u8>> {
        let message_key: [u8; 16] = packet[8..24].try_into().unwrap();
        let mut data = packet[24..].to_vec();
        let (key, iv) = cipher(&self.key, &message_key, 0);
        ige_decrypt(&mut data, &key, &iv);
        assert_eq!(message_key, message_key_of(&self.key, &data, 0));

        let input = &mut Cursor::from_slice(&data);
        let salt = i64::deserialize(input).unwrap();
        self.session = i64::deserialize(input).unwrap();
        let (id, body) = message(input);
        if salt != SALT {
            let wrong =
                types::BadServerSalt { bad_msg_id: id, bad_msg_seqno: 0, error_code: 48, new_server_salt: SALT };
            return vec![enums::BadMsgNotification::BadServerSalt(wrong).to_bytes()];
        }
        if u32::from_bytes(&body).unwrap() != CONTAINER {
            return self.reply(id, &body).into_iter().collect();
        }
        let inner = &mut Cursor::from_slice(&body[4..]);
        let count = u32::deserialize(inner).unwrap();
        let messages: Vec<_> = (0..count).map(|_| message(inner)).collect();
        messages.iter().filter_map(|(id, body)| self.reply(*id, body)).collect()
    }

    fn reply(&mut self, id: i64, body: &[u8]) -> Option<Vec<u8>> {
        let kind = u32::from_bytes(body).unwrap();
        if kind == types::MsgsAck::CONSTRUCTOR_ID {
            return None;
        }
        if kind == GetFutureSalts::CONSTRUCTOR_ID {
            let salt = types::FutureSalt { valid_since: 0, valid_until: i32::MAX, salt: SALT };
            let salts = RawVec(vec![salt.clone(), salt]);
            return Some(enums::FutureSalts::Salts(types::FutureSalts { req_msg_id: id, now: 1, salts }).to_bytes());
        }
        let answer = if kind == InvokeWithLayer::<()>::CONSTRUCTOR_ID {
            let head = [
                LAYER.to_bytes(),
                InvokeWithoutUpdates::<()>::CONSTRUCTOR_ID.to_bytes(),
                InitConnection::<()>::CONSTRUCTOR_ID.to_bytes(),
                0_i32.to_bytes(),
                12345_i32.to_bytes(),
                "HuangNotes".to_owned().to_bytes(),
            ];
            assert!(body[4..].starts_with(&head.concat()));
            self.greeted = true;
            configuration()
        } else {
            assert!(self.greeted, "a request came before the greeting");
            match self.telegram.answer(self.centre, body) {
                Ok(answer) => answer,
                Err(failure) => {
                    let InvocationError::Rpc(error) = failure.error else {
                        return None;
                    };
                    let value = error.value.map_or(String::new(), |value| format!("_{value}"));
                    let error_message = error.name + &value;
                    let error = types::RpcError { error_code: error.code, error_message };
                    enums::RpcError::Error(error).to_bytes()
                }
            }
        };
        Some([RPC_RESULT.to_bytes(), id.to_bytes(), answer].concat())
    }

    async fn send(&mut self, body: Vec<u8>) -> io::Result<()> {
        self.sent += 1;
        let id = 1_700_000_000_i64 << 32 | self.sent << 2 | 1;
        let mut data = [SALT.to_bytes(), self.session.to_bytes(), id.to_bytes()].concat();
        data.extend([1_i32.to_bytes(), (body.len() as i32).to_bytes(), body].concat());
        data.resize((data.len() + 12).next_multiple_of(16), 0);
        let message_key = message_key_of(&self.key, &data, 8);
        let (key, iv) = cipher(&self.key, &message_key, 8);
        ige_encrypt(&mut data, &key, &iv);
        let mut packet = DequeBuffer::with_capacity(data.len() + 64, 64);
        packet.extend_back(&AuthKey::from_bytes(self.key).key_id());
        packet.extend_back(&message_key);
        packet.extend_back(&data);
        self.framing.pack(&mut packet);
        self.stream.write_all(&packet[..]).await
    }
}

fn message(input: &mut Cursor<'_>) -> (i64, Vec<u8>) {
    let id = i64::deserialize(input).unwrap();
    let _sequence = i32::deserialize(input).unwrap();
    let mut body = vec![0; i32::deserialize(input).unwrap() as usize];
    input.read_exact(&mut body).unwrap();
    (id, body)
}

/// `side` is 0 for what the client sends and 8 for what the server sends.
fn message_key_of(key: &Key, data: &[u8], side: usize) -> [u8; 16] {
    let hash = Sha256::new().chain_update(&key[88 + side..][..32]).chain_update(data).finalize();
    hash[8..24].try_into().unwrap()
}

fn cipher(key: &Key, message_key: &[u8; 16], side: usize) -> ([u8; 32], [u8; 32]) {
    let a = Sha256::new().chain_update(message_key).chain_update(&key[side..][..36]).finalize();
    let b = Sha256::new().chain_update(&key[40 + side..][..36]).chain_update(message_key).finalize();
    let mix = |x: &[u8], y: &[u8]| [&x[..8], &y[8..24], &x[24..32]].concat().try_into().unwrap();
    (mix(&a, &b), mix(&b, &a))
}

fn configuration() -> Vec<u8> {
    let moved = types::DcOption {
        ipv6: false,
        media_only: false,
        tcpo_only: false,
        cdn: false,
        r#static: true,
        this_port_only: false,
        id: 3,
        ip_address: "10.0.0.3".into(),
        port: 443,
        secret: None,
    };
    let zeros = |count: usize| vec![0_u8; 4 * count];
    [
        types::Config::CONSTRUCTOR_ID.to_bytes(),
        zeros(1),                     // flags
        1_700_000_000_i32.to_bytes(), // date
        zeros(1),                     // expires
        false.to_bytes(),             // test_mode
        5_i32.to_bytes(),             // this_dc
        vec![enums::DcOption::from(moved)].to_bytes(),
        "apv3.stel.com".to_owned().to_bytes(),
        zeros(21), // chat_size_max to call_packet_timeout_ms
        "https://t.me/".to_owned().to_bytes(),
        zeros(3), // caption_length_max to webfile_dc_id
    ]
    .concat()
}
