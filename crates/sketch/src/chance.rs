//! Names and numbers that nothing else has.

use std::cell::Cell;
use std::hash::{BuildHasher, RandomState};

use crate::element::Name;

thread_local! {
    static STATE: Cell<u64> = Cell::new(RandomState::new().hash_one("sketch"));
}

/// SplitMix64, which is good enough where nothing has to stay secret.
fn next() -> u64 {
    let state = STATE.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
    STATE.set(state);
    let z = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// From 0 up to 2^31, as seeds and nonces are.
pub fn integer() -> i64 {
    (next() >> 33) as i64
}

/// Like those that Excalidraw makes, so that they can be used in links as well.
pub fn id() -> Name {
    const LETTERS: &[u8; 64] = b"useandom-26T198340PX75pxJACKVERYMINDBUSHWOLF_GQZbfghjklqvwyzrict";
    let id: String = (0..21).map(|_| char::from(LETTERS[(next() >> 58) as usize])).collect();
    id.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_are_the_same() {
        let mut ids: Vec<Name> = (0..1000).map(|_| id()).collect();
        assert!(ids.iter().all(|id| id.len() == 21));
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 1000);
        assert!((0..1000).all(|_| (0..1 << 31).contains(&integer())));
    }
}
