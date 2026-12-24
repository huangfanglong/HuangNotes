//! Connections to Telegram's data centres.

use std::io::ErrorKind;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use grammers_mtproto::mtp::Encrypted;
use grammers_mtproto::transport::Full;
use grammers_mtsender::{InvocationError, Sender, ServerAddr, connect, connect_with_auth};
use grammers_tl_types::functions::help::GetConfig;
use grammers_tl_types::functions::{InitConnection, InvokeWithLayer, InvokeWithoutUpdates};
use grammers_tl_types::{self as tl, Cursor, Deserializable, RemoteCall, Serializable};
use parking_lot::Mutex;
use tokio::sync::Semaphore;
use tokio::time::timeout;

use super::errors::unknown_key;
use super::session::Session;
use crate::net::allowance;

/// An unused connection is trusted this long. After a longer pause the computer
/// probably slept, and Telegram closes quiet connections anyway.
const FRESH: Duration = Duration::from_secs(75);
/// Telegram turns away an address that opens many connections at once.
const CONNECTIONS: usize = 8;

pub struct Failure {
    pub error: InvocationError,
    /// The connection was an old one, so a new one may do better.
    pub stale: bool,
}

/// How requests travel. Tests put a pretend Telegram here.
#[async_trait]
pub trait Wire: Send + Sync {
    /// Sends a serialised request and returns the serialised answer.
    async fn send(&self, centre: i32, request: &[u8], limit: Duration) -> Result<Vec<u8>, Failure>;
}

type Connection = Sender<Full, Encrypted>;

struct Idle {
    centre: i32,
    connection: Connection,
    since: SystemTime,
}

/// Keeps connections open and gives every request one of its own, so a dead one
/// takes nothing else down.
///
/// The pool of grammers isn't used because it signs up for updates: Telegram
/// would send this program every message of every chat the user is in.
pub struct Network {
    api_id: i32,
    session: Arc<Mutex<Session>>,
    idle: Mutex<Vec<Idle>>,
    slots: Semaphore,
    /// Held while a key is made, so that no data centre gets two.
    pairing: tokio::sync::Mutex<()>,
}

impl Network {
    pub fn new(api_id: i32, session: Arc<Mutex<Session>>) -> Self {
        Self {
            api_id,
            session,
            idle: Mutex::default(),
            slots: Semaphore::new(CONNECTIONS),
            pairing: tokio::sync::Mutex::default(),
        }
    }

    fn take(&self, centre: i32) -> Option<Connection> {
        let session = self.session.lock();
        let mut idle = self.idle.lock();
        idle.retain(|one| {
            // A clock that was set back counts as a long pause, too.
            one.since.elapsed().is_ok_and(|pause| pause < FRESH)
                && session.key(one.centre) == Some(one.connection.auth_key())
        });
        let found = idle.iter().rposition(|one| one.centre == centre)?;
        Some(idle.swap_remove(found).connection)
    }

    async fn open(&self, centre: i32) -> Result<Connection, InvocationError> {
        let opening = async {
            let mut connection = self.dial(centre).await?;
            let config = match connection.invoke(&self.hello()).await {
                Err(error) if unknown_key(&error) && self.forget_key(centre) => {
                    connection = self.dial(centre).await?;
                    connection.invoke(&self.hello()).await?
                }
                answer => answer?,
            };
            let tl::enums::Config::Config(config) = config;
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            self.session.lock().learn(&config, now as i64);
            Ok(connection)
        };
        timeout(allowance(0), opening).await.unwrap_or_else(|_| Err(timed_out()))
    }

    /// Connects, and agrees on a key first if there is none.
    async fn dial(&self, centre: i32) -> Result<Connection, InvocationError> {
        let pairing = self.pairing.lock().await;
        let place = self.session.lock().centres.get(&centre).cloned();
        let place = place.ok_or(InvocationError::InvalidDc)?;
        let address = ServerAddr::Tcp { address: place.address.into() };
        if let Some(key) = place.key {
            drop(pairing);
            return Ok(connect_with_auth(Full::new(), address, key).await?);
        }
        let connection = connect(Full::new(), address).await?;
        self.session.lock().set_key(centre, Some(connection.auth_key()));
        Ok(connection)
    }

    /// Telegram drops keys that nobody signed in with. The key of a signed-in
    /// account stays, because without it the account is lost for good.
    fn forget_key(&self, centre: i32) -> bool {
        let mut session = self.session.lock();
        if session.user.is_some() && session.home == centre {
            return false;
        }
        session.set_key(centre, None);
        true
    }

    /// The first request on a connection. The device name shows up in the
    /// user's list of signed-in devices.
    fn hello(&self) -> impl RemoteCall<Return = tl::enums::Config> + use<> {
        InvokeWithLayer {
            layer: tl::LAYER,
            query: InvokeWithoutUpdates {
                query: InitConnection {
                    api_id: self.api_id,
                    device_model: "HuangNotes".into(),
                    system_version: std::env::consts::OS.into(),
                    app_version: env!("CARGO_PKG_VERSION").into(),
                    system_lang_code: "en".into(),
                    lang_pack: String::new(),
                    lang_code: "en".into(),
                    proxy: None,
                    params: None,
                    query: GetConfig {},
                },
            },
        }
    }
}

#[async_trait]
impl Wire for Network {
    async fn send(&self, centre: i32, request: &[u8], limit: Duration) -> Result<Vec<u8>, Failure> {
        let _slot = self.slots.acquire().await;
        let old = self.take(centre);
        let stale = old.is_some();
        let mut connection = match old {
            Some(connection) => connection,
            None => match self.open(centre).await {
                Ok(connection) => connection,
                Err(error) => return Err(Failure { error, stale }),
            },
        };
        let answer = timeout(limit, connection.invoke(&Raw(request.to_vec()))).await;
        let answer = answer.unwrap_or_else(|_| Err(timed_out()));
        if let Ok(_) | Err(InvocationError::Rpc(_)) = &answer {
            self.idle.lock().push(Idle { centre, connection, since: SystemTime::now() });
            return answer.map(|raw| raw.0).map_err(|error| Failure { error, stale: false });
        }
        // The others are as old as this one, so they are probably dead as well.
        self.idle.lock().retain(|one| one.centre != centre);
        answer.map(|raw| raw.0).map_err(|error| Failure { error, stale })
    }
}

fn timed_out() -> InvocationError {
    InvocationError::Io(ErrorKind::TimedOut.into())
}

/// A request that is serialised already, or an answer that isn't read yet.
struct Raw(Vec<u8>);

impl Serializable for Raw {
    fn serialize(&self, sink: &mut impl FnMut(&[u8])) {
        sink(&self.0);
    }
}

impl Deserializable for Raw {
    fn deserialize(input: &mut Cursor<'_>) -> tl::deserialize::Result<Self> {
        let mut rest = Vec::new();
        input.read_to_end(&mut rest)?;
        Ok(Raw(rest))
    }
}

impl RemoteCall for Raw {
    type Return = Raw;
}
