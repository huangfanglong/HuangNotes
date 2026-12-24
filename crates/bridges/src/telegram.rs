//! A private channel in the user's Telegram account.
//!
//! Signs in with the user's own API ID and touches no chat but that channel.

mod errors;
mod session;
mod storage;
#[cfg(test)]
mod tests;
mod wire;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use grammers_crypto::two_factor_auth::{calculate_2fa, check_p_and_g};
use grammers_mtsender::InvocationError;
use grammers_tl_types::functions::{InvokeWithoutUpdates, account, auth, users};
use grammers_tl_types::{Deserializable, Identifiable, RemoteCall, Serializable, enums, types};
use huangnotes_remote::{RemoteError, Result};
use parking_lot::Mutex;
use tokio::time::{Instant, sleep};

use crate::net::allowance;
use errors::{NO_ACCOUNT, explain};
use session::Session;
use wire::{Network, Wire};

pub use storage::TelegramRemote;

/// Pauses of up to this many seconds are waited out inside a call.
const PATIENCE: u32 = 60;
/// Pauses in a row before a call gives up.
const PAUSES: u32 = 5;
/// Shortest time between two questions whether somebody scanned the QR code.
const QR_INTERVAL: Duration = Duration::from_secs(3);

#[derive(Clone)]
pub struct TelegramConfig {
    pub api_id: i32,
    pub api_hash: String,
}

/// API hash left out.
impl fmt::Debug for TelegramConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TelegramConfig").field("api_id", &self.api_id).finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignIn {
    Done {
        name: String,
    },
    /// The account has two-step verification, so `submit_password` comes next.
    Password {
        hint: Option<String>,
    },
}

/// A Telegram account, or a sign-in on the way to one. Clones share it.
#[derive(Clone)]
pub struct TelegramClient(Arc<Inner>);

struct Inner {
    config: TelegramConfig,
    session: Arc<Mutex<Session>>,
    wire: Box<dyn Wire>,
    code: Mutex<Option<SentCode>>,
    qr: Mutex<Option<Qr>>,
}

#[derive(Clone)]
struct SentCode {
    phone: String,
    hash: String,
    by_mail: bool,
}

struct Qr {
    url: String,
    expires: i64,
    asked: Instant,
    /// Set when a new QR code was asked for and the old one had worked.
    outcome: Option<SignIn>,
}

enum LoginToken {
    Waiting(types::auth::LoginToken),
    Accepted(SignIn),
}

impl fmt::Debug for TelegramClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TelegramClient").field("config", &self.0.config).finish_non_exhaustive()
    }
}

impl TelegramClient {
    /// `session` is what `session()` returned earlier, or `None` for a new
    /// sign-in. Connects when the first request is made, so this works offline.
    pub async fn connect(config: TelegramConfig, session: Option<&[u8]>) -> Result<Self> {
        let config = TelegramConfig { api_hash: config.api_hash.trim().to_owned(), ..config };
        let hex = config.api_hash.bytes().all(|b| b.is_ascii_hexdigit());
        if config.api_id <= 0 || config.api_hash.len() != 32 || !hex {
            return Err(RemoteError::Other(
                "That is not a Telegram API ID and hash. Copy both from my.telegram.org.".into(),
            ));
        }
        let session = match session {
            None => Session::new(),
            Some(bytes) => Session::from_bytes(bytes).ok_or_else(|| {
                RemoteError::SignedOut("The saved Telegram sign-in can't be read. Connect your account again.".into())
            })?,
        };
        let session = Arc::new(Mutex::new(session));
        let wire = Network::new(config.api_id, session.clone());
        Ok(Self::with_wire(config, session, Box::new(wire)))
    }

    fn with_wire(config: TelegramConfig, session: Arc<Mutex<Session>>, wire: Box<dyn Wire>) -> Self {
        Self(Arc::new(Inner { config, session, wire, code: Mutex::default(), qr: Mutex::default() }))
    }

    /// Bytes to keep in the operating system's credential store.
    pub fn session(&self) -> Vec<u8> {
        self.0.session.lock().to_bytes()
    }

    /// Name of the account if one is signed in. Offline it is the last one known.
    pub async fn account(&self) -> Result<Option<String>> {
        let Some(known) = self.0.session.lock().user.clone() else {
            return Ok(None);
        };
        let request = users::GetUsers { id: vec![enums::InputUser::UserSelf] };
        match self.ask(&request).await.map_err(explain) {
            Ok(users) => {
                let name = users.first().map_or(known, display_name);
                self.0.session.lock().user = Some(name.clone());
                Ok(Some(name))
            }
            Err(RemoteError::Offline(_)) => Ok(Some(known)),
            Err(RemoteError::SignedOut(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Has Telegram send a code, normally to the user's other Telegram apps.
    pub async fn request_code(&self, phone: &str) -> Result<()> {
        self.start_over();
        let settings = types::CodeSettings {
            allow_flashcall: false,
            current_number: false,
            allow_app_hash: false,
            allow_missed_call: false,
            allow_firebase: false,
            unknown_number: false,
            logout_tokens: None,
            token: None,
            app_sandbox: None,
        };
        let request = auth::SendCode {
            phone_number: phone.trim().to_owned(),
            api_id: self.0.config.api_id,
            api_hash: self.0.config.api_hash.clone(),
            settings: settings.into(),
        };
        use enums::auth::{SentCode as Sent, SentCodeType as Kind};
        let sent = match self.ask(&request).await.map_err(explain)? {
            Sent::Code(sent) if !matches!(sent.r#type, Kind::SetUpEmailRequired(_)) => {
                let by_mail = matches!(sent.r#type, Kind::EmailCode(_));
                SentCode { phone: request.phone_number, hash: sent.phone_code_hash, by_mail }
            }
            _ => {
                return Err(RemoteError::Other(
                    "Telegram sends codes for this number to its own apps only. Sign in with the \
                     QR code instead."
                        .into(),
                ));
            }
        };
        *self.0.code.lock() = Some(sent);
        Ok(())
    }

    pub async fn submit_code(&self, code: &str) -> Result<SignIn> {
        let sent = self.0.code.lock().clone();
        let sent = sent.ok_or_else(|| RemoteError::Other("Ask for a code first.".into()))?;
        match self.ask(&sign_in(sent, code)).await {
            Ok(answer) => self.signed_in(answer),
            Err(error) if error.is("SESSION_PASSWORD_NEEDED") => self.password_needed().await,
            Err(error) => Err(explain(error)),
        }
    }

    pub async fn submit_password(&self, password: &str) -> Result<SignIn> {
        let settings = self.password_settings().await?;
        let password = password.as_bytes().to_vec();
        let proof = tokio::task::spawn_blocking(move || prove(settings, password)).await;
        let password = proof.ok().flatten().ok_or_else(|| {
            RemoteError::Other(
                "HuangNotes can't answer Telegram's question for the password. Look for an update.".into(),
            )
        })?;
        let answer = self.ask(&auth::CheckPassword { password: password.into() }).await;
        self.signed_in(answer.map_err(explain)?)
    }

    /// A `tg://login?token=...` URL to show as a QR code, and when it expires in
    /// Unix seconds. Call it again then.
    pub async fn qr_url(&self) -> Result<(String, i64)> {
        let scanned = |qr: &Qr| qr.outcome.is_some().then(|| (qr.url.clone(), qr.expires));
        if let Some(shown) = self.0.qr.lock().as_ref().and_then(scanned) {
            return Ok(shown);
        }
        self.start_over();
        let token = self.login_token().await?;
        let mut qr = self.0.qr.lock();
        let (url, expires, outcome) = match (token, qr.take()) {
            (LoginToken::Waiting(token), _) => {
                let url = format!("tg://login?token={}", URL_SAFE_NO_PAD.encode(token.token));
                let expires = i64::from(token.expires) - self.0.session.lock().clock;
                (url, expires, None)
            }
            // The code was scanned at the last moment. `qr_poll` tells.
            (LoginToken::Accepted(step), Some(shown)) => (shown.url, shown.expires, Some(step)),
            (LoginToken::Accepted(step), None) => (String::new(), 0, Some(step)),
        };
        *qr = Some(Qr { url: url.clone(), expires, asked: Instant::now(), outcome });
        Ok((url, expires))
    }

    /// `None` while nobody has scanned the code. May be called at any rate.
    pub async fn qr_poll(&self) -> Result<Option<SignIn>> {
        {
            let mut shown = self.0.qr.lock();
            let Some(qr) = shown.as_mut() else {
                return Ok(None);
            };
            if let Some(step) = qr.outcome.take() {
                *shown = None;
                return Ok(Some(step));
            }
            if qr.asked.elapsed() < QR_INTERVAL {
                return Ok(None);
            }
            qr.asked = Instant::now();
        }
        match self.login_token().await? {
            LoginToken::Waiting(_) => Ok(None),
            LoginToken::Accepted(step) => {
                *self.0.qr.lock() = None;
                Ok(Some(step))
            }
        }
    }

    /// Ends the sign-in on Telegram's side and forgets it here.
    pub async fn sign_out(&self) -> Result<()> {
        match self.ask(&auth::LogOut {}).await.map_err(explain) {
            Ok(_) | Err(RemoteError::SignedOut(_)) => {
                *self.0.session.lock() = Session::new();
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    /// Finds the private storage channel, or creates it.
    pub async fn remote(&self) -> Result<TelegramRemote> {
        TelegramRemote::open(self.clone()).await.map_err(explain)
    }

    /// A new sign-in gets new keys if an account used the old ones.
    fn start_over(&self) {
        let mut session = self.0.session.lock();
        if session.user.is_some() {
            *session = Session::new();
        }
    }

    /// Asks what became of the QR code. Until somebody scans it, Telegram
    /// answers with the same token, and with a new one once that has expired.
    async fn login_token(&self) -> Result<LoginToken> {
        use enums::auth::LoginToken as Token;
        let TelegramConfig { api_id, api_hash } = self.0.config.clone();
        let request = auth::ExportLoginToken { api_id, api_hash, except_ids: Vec::new() };
        let mut answer = self.ask(&request).await;
        if let Ok(Token::MigrateTo(there)) = answer {
            self.0.session.lock().move_to(there.dc_id);
            answer = self.ask(&auth::ImportLoginToken { token: there.token }).await;
        }
        match answer {
            Ok(Token::Token(token)) => Ok(LoginToken::Waiting(token)),
            Ok(Token::Success(done)) => self.signed_in(done.authorization).map(LoginToken::Accepted),
            Ok(Token::MigrateTo(_)) => Err(explain(InvocationError::InvalidDc)),
            Err(error) if error.is("SESSION_PASSWORD_NEEDED") => self.password_needed().await.map(LoginToken::Accepted),
            Err(error) => Err(explain(error)),
        }
    }

    fn signed_in(&self, answer: enums::auth::Authorization) -> Result<SignIn> {
        match answer {
            enums::auth::Authorization::Authorization(done) => {
                let name = display_name(&done.user);
                self.0.session.lock().user = Some(name.clone());
                *self.0.code.lock() = None;
                Ok(SignIn::Done { name })
            }
            // Telegram offers to open an account. That is not ours to do.
            enums::auth::Authorization::SignUpRequired(_) => Err(RemoteError::Other(NO_ACCOUNT.into())),
        }
    }

    async fn password_needed(&self) -> Result<SignIn> {
        let hint = self.password_settings().await?.hint;
        Ok(SignIn::Password { hint: hint.filter(|hint| !hint.is_empty()) })
    }

    async fn password_settings(&self) -> Result<types::account::Password> {
        let enums::account::Password::Password(settings) = self.ask(&account::GetPassword {}).await.map_err(explain)?;
        Ok(settings)
    }

    /// Sends a small request to the account's data centre.
    async fn ask<R: RemoteCall>(&self, request: &R) -> Result<R::Return, InvocationError> {
        self.ask_in(None, request, 0).await
    }

    /// Sends a request that moves about `bytes`, to the account's data centre
    /// unless another is given. Waits out short pauses, and tries once more if
    /// an old connection turns out to be dead.
    async fn ask_in<R: RemoteCall>(
        &self,
        centre: Option<i32>,
        request: &R,
        bytes: usize,
    ) -> Result<R::Return, InvocationError> {
        // Marked so that Telegram doesn't start sending what happens in chats.
        let mut body = InvokeWithoutUpdates::<()>::CONSTRUCTOR_ID.to_bytes();
        request.serialize(&mut |bytes| body.extend_from_slice(bytes));
        let (mut pauses, mut moves, mut repeated) = (0, 0, false);
        loop {
            let target = centre.unwrap_or_else(|| self.0.session.lock().home);
            let failure = match self.0.wire.send(target, &body, allowance(bytes)).await {
                Ok(answer) => return Ok(R::Return::from_bytes(&answer)?),
                Err(failure) => failure,
            };
            let (code, value) = match &failure.error {
                InvocationError::Rpc(error) => (error.code, error.value),
                _ => (0, None),
            };
            match value {
                Some(seconds) if code == 420 && seconds <= PATIENCE && pauses < PAUSES => {
                    pauses += 1;
                    sleep(Duration::from_secs(u64::from(seconds) + 1)).await;
                }
                Some(home) if code == 303 && centre.is_none() && moves < 3 => {
                    moves += 1;
                    self.0.session.lock().move_to(home as i32);
                }
                _ if failure.stale && !repeated => repeated = true,
                _ => return Err(failure.error),
            }
        }
    }
}

fn sign_in(sent: SentCode, code: &str) -> auth::SignIn {
    // Telegram shows codes as "12 345" or "12-345".
    let digits: String = code.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    let plain = digits.bytes().all(|b| b.is_ascii_digit());
    let code = if plain { digits } else { code.trim().to_owned() };
    let by_mail = sent.by_mail.then(|| types::EmailVerificationCode { code: code.clone() }.into());
    auth::SignIn {
        phone_number: sent.phone,
        phone_code_hash: sent.hash,
        phone_code: (!sent.by_mail).then_some(code),
        email_verification: by_mail,
    }
}

/// Proves that the user knows the password without sending it. `None` if
/// Telegram asks in a way that isn't known or isn't safe to answer.
fn prove(settings: types::account::Password, password: Vec<u8>) -> Option<types::InputCheckPasswordSrp> {
    use enums::PasswordKdfAlgo::Sha256Sha256Pbkdf2Hmacsha512iter100000Sha256ModPow as Known;
    let Some(Known(algo)) = settings.current_algo else {
        return None;
    };
    let theirs = settings.srp_b?;
    let mut padded = vec![0; 256_usize.checked_sub(theirs.len())?];
    padded.extend_from_slice(&theirs);
    let in_range = padded.iter().any(|b| *b != 0) && padded < algo.p;
    if !(2..=7).contains(&algo.g) || !check_p_and_g(&algo.p, &algo.g) || !in_range {
        return None;
    }
    let mut secret = vec![0; 256];
    getrandom::fill(&mut secret).ok()?;
    let (m1, a) = calculate_2fa(&algo.salt1, &algo.salt2, &algo.p, &algo.g, theirs, secret, password);
    Some(types::InputCheckPasswordSrp { srp_id: settings.srp_id?, a: a.to_vec(), m1: m1.to_vec() })
}

fn display_name(user: &enums::User) -> String {
    let enums::User::User(user) = user else {
        return "Telegram".into();
    };
    let names = [&user.first_name, &user.last_name].into_iter().flatten();
    let name = names.map(|name| name.trim()).collect::<Vec<_>>().join(" ").trim().to_owned();
    if !name.is_empty() {
        return name;
    }
    user.username.as_ref().map_or_else(|| "Telegram".into(), |name| format!("@{name}"))
}
