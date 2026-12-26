use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

pub(crate) fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    // Fails only when the operating system has no source of randomness, and
    // then no key made here could be trusted.
    getrandom::fill(&mut bytes).expect("the operating system provides random bytes");
    bytes
}

/// A random name of lowercase letters and digits.
pub(crate) fn random_name(len: usize) -> String {
    const ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = String::with_capacity(len);
    while out.len() < len {
        for byte in random::<32>() {
            // 252 is the largest multiple of 36 in a byte.
            if byte < 252 && out.len() < len {
                out.push(ALPHABET[(byte % 36) as usize] as char);
            }
        }
    }
    out
}

pub(crate) fn new_id() -> String {
    random_name(16)
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// The time in a stamp of the clock below.
pub(crate) fn time_of(stamp: &str) -> Option<i64> {
    i64::from_str_radix(stamp.get(..12)?, 16).ok()
}

/// A hybrid logical clock. Stamps sort by time as strings, never repeat, and
/// always come after every stamp this device has seen, even when another
/// device's clock runs ahead.
pub(crate) struct Clock {
    device: String,
    last: Mutex<(u64, u16)>,
}

impl Clock {
    pub fn new(device: String) -> Self {
        Self { device, last: Mutex::new((0, 0)) }
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    pub fn stamp(&self) -> String {
        let mut last = self.last.lock();
        let now = now_ms() as u64;
        *last = match *last {
            (ms, _) if now > ms => (now, 0),
            (ms, u16::MAX) => (ms + 1, 0),
            (ms, n) => (ms, n + 1),
        };
        format!("{:012x}{:04x}{}", last.0, last.1, self.device)
    }

    pub fn observe(&self, stamp: &str) {
        let part = |range: std::ops::Range<usize>| stamp.get(range).and_then(|s| u64::from_str_radix(s, 16).ok());
        if let (Some(ms), Some(n)) = (part(0..12), part(12..16)) {
            let mut last = self.last.lock();
            *last = (*last).max((ms, n as u16));
        }
    }
}

/// Which edits a version of a note contains: a counter for each device.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Versions(BTreeMap<String, u64>);

impl Versions {
    pub fn parse(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn bump(&mut self, device: &str) {
        *self.0.entry(device.to_owned()).or_default() += 1;
    }

    pub fn join(&mut self, other: &Self) {
        for (device, &n) in &other.0 {
            let mine = self.0.entry(device.clone()).or_default();
            *mine = n.max(*mine);
        }
    }

    /// `None` when each side has edits the other lacks.
    pub fn compare(&self, other: &Self) -> Option<Ordering> {
        match (self.contains(other), other.contains(self)) {
            (true, true) => Some(Ordering::Equal),
            (true, false) => Some(Ordering::Greater),
            (false, true) => Some(Ordering::Less),
            (false, false) => None,
        }
    }

    pub fn contains(&self, other: &Self) -> bool {
        other.0.iter().all(|(device, n)| self.0.get(device).is_some_and(|m| m >= n))
    }

    pub fn total(&self) -> u64 {
        self.0.values().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_rise_and_follow_what_was_seen() {
        let clock = Clock::new("aaaaaaaa".into());
        let first = clock.stamp();
        let second = clock.stamp();
        assert!(second > first);
        let future = format!("{:012x}{:04x}{}", now_ms() as u64 + 86_400_000, 7, "bbbbbbbb");
        clock.observe(&future);
        assert!(clock.stamp() > future);
    }

    #[test]
    fn versions_compare() {
        let (mut a, mut b) = (Versions::default(), Versions::default());
        assert_eq!(a.compare(&b), Some(Ordering::Equal));
        a.bump("x");
        assert_eq!(a.compare(&b), Some(Ordering::Greater));
        b.bump("y");
        assert_eq!(a.compare(&b), None);
        a.join(&b);
        assert_eq!(a.compare(&b), Some(Ordering::Greater));
    }
}
