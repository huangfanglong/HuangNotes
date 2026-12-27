//! Names for things on a board, which no other device gives as well.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Twelve letters, as earlier versions made them.
pub fn new_id() -> String {
    // The system gives every new state other keys, so its hashes are chance.
    let chance = [0u8, 1].map(|part| RandomState::new().hash_one(part));
    let letter = |at: usize| LETTERS[(chance[at / 6] >> (at % 6 * 6)) as usize & 63] as char;
    (0..12).map(letter).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_name_is_another_one() {
        let all: HashSet<String> = (0..5000).map(|_| new_id()).collect();
        assert_eq!(all.len(), 5000);
        assert!(all.iter().all(|id| id.len() == 12 && id.bytes().all(|b| LETTERS.contains(&b))));
    }
}
