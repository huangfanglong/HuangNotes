//! Position keys for siblings. A key can always be made between two others, so
//! moving a note changes that note only. Keys compare as plain strings.
//!
//! The scheme is David Greenspan's "Implementing Fractional Indexing": an
//! integer part whose first letter gives its length, then an optional fraction.

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

fn value(digit: u8) -> usize {
    DIGITS.iter().position(|&d| d == digit).unwrap_or(0)
}

/// A key after `before` and before `after`. `None` when the two are equal or in
/// the wrong order, which happens after two devices insert in the same place.
pub(crate) fn between(before: Option<&str>, after: Option<&str>) -> Option<String> {
    match (before, after) {
        (None, None) => Some("a0".into()),
        (None, Some(b)) => {
            let ib = integer(b)?;
            if ib.len() < b.len() {
                return Some(ib.into());
            }
            step(ib, false)
        }
        (Some(a), None) => {
            let ia = integer(a)?;
            step(ia, true).or_else(|| Some(format!("{ia}{}", middle(&a[ia.len()..], None))))
        }
        (Some(a), Some(b)) => {
            if a >= b {
                return None;
            }
            let (ia, ib) = (integer(a)?, integer(b)?);
            if ia == ib {
                return Some(format!("{ia}{}", middle(&a[ia.len()..], Some(&b[ib.len()..]))));
            }
            match step(ia, true) {
                Some(next) if next.as_str() < b => Some(next),
                _ => Some(format!("{ia}{}", middle(&a[ia.len()..], None))),
            }
        }
    }
}

/// `n` keys in order, for numbering siblings afresh.
pub(crate) fn sequence(n: usize) -> Vec<String> {
    let mut keys: Vec<String> = Vec::with_capacity(n);
    for _ in 0..n {
        let next = between(keys.last().map(String::as_str), None);
        keys.push(next.unwrap_or_else(|| "a0".into()));
    }
    keys
}

fn integer(key: &str) -> Option<&str> {
    let head = *key.as_bytes().first()?;
    let len = match head {
        b'a'..=b'z' => (head - b'a') as usize + 2,
        b'A'..=b'Z' => (b'Z' - head) as usize + 2,
        _ => return None,
    };
    key.get(..len)
}

/// The next or the previous integer part.
fn step(int: &str, up: bool) -> Option<String> {
    let bytes = int.as_bytes();
    let head = bytes[0];
    let mut digits = bytes[1..].to_vec();
    let (wrap, reset) = if up { (61, b'0') } else { (0, b'z') };
    for digit in digits.iter_mut().rev() {
        let v = value(*digit);
        if v == wrap {
            *digit = reset;
            continue;
        }
        *digit = DIGITS[if up { v + 1 } else { v - 1 }];
        return Some(format!("{}{}", head as char, String::from_utf8_lossy(&digits)));
    }
    let head = match (head, up) {
        (b'Z', true) => return Some("a0".into()),
        (b'a', false) => return Some("Zz".into()),
        (b'z', true) | (b'A', false) => return None,
        (h, true) => h + 1,
        (h, false) => h - 1,
    };
    // Lengths grow away from the middle of the range on both sides.
    if up == (head > b'a') {
        digits.push(reset)
    } else {
        digits.pop().map(drop).unwrap_or(())
    }
    Some(format!("{}{}", head as char, String::from_utf8_lossy(&digits)))
}

/// A fraction between two others. Neither ends in `0`.
fn middle(a: &str, b: Option<&str>) -> String {
    let (ab, bb) = (a.as_bytes(), b.map(str::as_bytes));
    if let Some(bb) = bb {
        let same = bb.iter().enumerate().take_while(|&(i, d)| ab.get(i).unwrap_or(&b'0') == d).count();
        if same > 0 {
            let rest = middle(a.get(same..).unwrap_or(""), b.map(|b| &b[same..]));
            return format!("{}{rest}", &b.unwrap_or("")[..same]);
        }
    }
    let low = ab.first().map_or(0, |&d| value(d));
    let high = bb.and_then(|b| b.first()).map_or(62, |&d| value(d));
    if high - low > 1 {
        return (DIGITS[(low + high).div_ceil(2)] as char).to_string();
    }
    match b {
        Some(b) if b.len() > 1 => b[..1].to_owned(),
        _ => format!("{}{}", DIGITS[low] as char, middle(a.get(1..).unwrap_or(""), None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_stay_in_order_wherever_they_are_inserted() {
        let mut keys = vec![between(None, None).unwrap()];
        // A fixed walk that inserts at the ends and all over the middle.
        let mut seed = 7usize;
        for _ in 0..3000 {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345) % (1 << 31);
            let at = match seed % 4 {
                0 => 0,
                1 => keys.len(),
                _ => seed / 7 % (keys.len() + 1),
            };
            let before = at.checked_sub(1).map(|i| keys[i].clone());
            let key = between(before.as_deref(), keys.get(at).map(String::as_str)).unwrap();
            keys.insert(at, key);
        }
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn repeated_ends_stay_short() {
        let keys = sequence(10_000);
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
        assert!(keys.iter().all(|k| k.len() <= 5));
        let mut first = "a0".to_owned();
        for _ in 0..5000 {
            let key = between(None, Some(&first)).unwrap();
            assert!(key < first);
            first = key;
        }
        assert!(first.len() <= 5);
    }

    #[test]
    fn equal_neighbours_have_no_key_between_them() {
        assert_eq!(between(Some("a1"), Some("a1")), None);
        assert_eq!(between(Some("a2"), Some("a1")), None);
    }
}
