//! What has to survive a restart: where Telegram's data centres are, the keys
//! agreed with them, and the account.

use std::collections::BTreeMap;
use std::net::SocketAddrV4;

use grammers_session::SessionData;
use grammers_tl_types::{self as tl, Cursor, Deserializable, Serializable};

const VERSION: u8 = 1;

pub type Key = [u8; 256];

#[derive(Clone, PartialEq)]
pub struct Centre {
    pub address: SocketAddrV4,
    pub key: Option<Key>,
}

/// A channel, with the proof that the account may use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub id: i64,
    pub access_hash: i64,
}

#[derive(Clone, PartialEq)]
pub struct Session {
    /// The data centre the account belongs to.
    pub home: i32,
    pub centres: BTreeMap<i32, Centre>,
    /// Name of the account, once signed in.
    pub user: Option<String>,
    /// The storage channel, once found.
    pub channel: Option<Channel>,
    /// How many seconds Telegram's clock is ahead of this one. Not saved.
    pub clock: i64,
}

impl Session {
    pub fn new() -> Self {
        let known = SessionData::default();
        let centres = known.dc_options.into_values();
        let centres = centres.map(|dc| (dc.id, Centre { address: dc.ipv4, key: None }));
        Self { home: known.home_dc, centres: centres.collect(), user: None, channel: None, clock: 0 }
    }

    pub fn key(&self, centre: i32) -> Option<Key> {
        self.centres.get(&centre)?.key
    }

    pub fn set_key(&mut self, centre: i32, key: Option<Key>) {
        if let Some(centre) = self.centres.get_mut(&centre) {
            centre.key = key;
        }
    }

    /// Follows the account to its data centre. The key made with the old one
    /// belongs to nobody.
    pub fn move_to(&mut self, home: i32) {
        self.set_key(self.home, None);
        self.home = home;
    }

    /// Takes over the addresses that Telegram announces.
    pub fn learn(&mut self, config: &tl::types::Config, now: i64) {
        self.clock = i64::from(config.date) - now;
        for tl::enums::DcOption::Option(option) in &config.dc_options {
            let special = option.ipv6 || option.media_only || option.tcpo_only || option.cdn;
            if special || !option.r#static {
                continue;
            }
            if let (Ok(ip), Ok(port)) = (option.ip_address.parse(), option.port.try_into()) {
                let address = SocketAddrV4::new(ip, port);
                let centre = self.centres.entry(option.id);
                centre.or_insert(Centre { address, key: None }).address = address;
            }
        }
    }

    /// Data centres without a key are left out, which keeps this small enough
    /// for the credential store of every system.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![VERSION];
        let mut write = |bytes: &[u8]| out.extend_from_slice(bytes);
        let keys = self.centres.iter().filter_map(|(id, dc)| Some((id, dc.address, dc.key?)));
        let keys: Vec<_> = keys.collect();
        self.home.serialize(&mut write);
        (keys.len() as i32).serialize(&mut write);
        for (id, address, key) in keys {
            id.serialize(&mut write);
            address.to_string().serialize(&mut write);
            key.as_slice().serialize(&mut write);
        }
        self.user.clone().unwrap_or_default().serialize(&mut write);
        let channel = self.channel.unwrap_or(Channel { id: 0, access_hash: 0 });
        channel.id.serialize(&mut write);
        channel.access_hash.serialize(&mut write);
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (&VERSION, rest) = bytes.split_first()? else {
            return None;
        };
        let input = &mut Cursor::from_slice(rest);
        let mut session = Self::new();
        session.home = i32::deserialize(input).ok()?;
        for _ in 0..i32::deserialize(input).ok()? {
            let id = i32::deserialize(input).ok()?;
            let address = String::deserialize(input).ok()?.parse().ok()?;
            let key = Vec::<u8>::deserialize(input).ok()?.try_into().ok()?;
            session.centres.insert(id, Centre { address, key: Some(key) });
        }
        session.user = Some(String::deserialize(input).ok()?).filter(|name| !name.is_empty());
        let id = i64::deserialize(input).ok()?;
        let access_hash = i64::deserialize(input).ok()?;
        session.channel = Some(Channel { id, access_hash }).filter(|channel| channel.id != 0);
        Some(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Session {
        let mut session = Session::new();
        session.home = 5;
        session.set_key(5, Some([7; 256]));
        session.set_key(1, Some(std::array::from_fn(|i| i as u8)));
        session.centres.insert(9, Centre { address: "10.0.0.9:80".parse().unwrap(), key: Some([1; 256]) });
        session.user = Some("Ann Li".into());
        session.channel = Some(Channel { id: 1_234_567_890, access_hash: -42 });
        session
    }

    #[test]
    fn survives_a_restart() {
        for session in [sample(), Session::new()] {
            assert!(Session::from_bytes(&session.to_bytes()).unwrap() == session);
        }
        assert_eq!(Session::new().centres.len(), 5);
    }

    #[test]
    fn fits_in_the_windows_credential_store() {
        // 2560 bytes, and a caller may turn them into base64 first.
        assert!(sample().to_bytes().len().div_ceil(3) * 4 < 2560);
    }

    #[test]
    fn refuses_what_it_did_not_write() {
        let bytes = sample().to_bytes();
        for cut in [0, 1, 5, 40, bytes.len() - 1] {
            assert!(Session::from_bytes(&bytes[..cut]).is_none(), "{cut}");
        }
        let mut newer = bytes;
        newer[0] = VERSION + 1;
        assert!(Session::from_bytes(&newer).is_none());
        assert!(Session::from_bytes(&[VERSION, 255, 255, 255, 255, 255, 255, 255, 127]).is_none());
    }
}
