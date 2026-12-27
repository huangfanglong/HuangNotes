//! Files written as letters, for addresses that hold a file themselves.

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let all = [part[0], part.get(1).copied().unwrap_or(0), part.get(2).copied().unwrap_or(0)];
        let bits = u32::from_be_bytes([0, all[0], all[1], all[2]]);
        for at in 0..4 {
            let letter = LETTERS[(bits >> (18 - at * 6)) as usize & 63];
            out.push(if at > part.len() { '=' } else { char::from(letter) });
        }
    }
    out
}

/// Nothing if it isn't what was expected.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for letter in text.bytes().filter(|letter| !letter.is_ascii_whitespace()) {
        if letter == b'=' {
            break;
        }
        let value = LETTERS.iter().position(|one| *one == letter)?;
        bits = bits << 6 | value as u32;
        count += 1;
        if count == 4 {
            out.extend_from_slice(&bits.to_be_bytes()[1..]);
            (bits, count) = (0, 0);
        }
    }
    match count {
        2 => out.push((bits >> 4) as u8),
        3 => out.extend_from_slice(&((bits >> 2) as u16).to_be_bytes()),
        1 => return None,
        _ => {}
    }
    Some(out)
}

/// An address that is the file itself.
pub fn address(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", encode(bytes))
}

/// The kind of file and the file that such an address holds.
pub fn file_of(address: &str) -> Option<(&str, Vec<u8>)> {
    let (kind, data) = address.strip_prefix("data:")?.split_once(',')?;
    let mime = kind.strip_suffix(";base64")?;
    Some((mime, decode(data)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_go_there_and_back() {
        for (plain, written) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(encode(plain.as_bytes()), written);
            assert_eq!(decode(written).unwrap(), plain.as_bytes());
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(file_of(&address("image/png", &all)), Some(("image/png", all)));
        assert_eq!(decode("Zm9*"), None);
        assert_eq!(file_of("https://example.com/a.png"), None);
    }
}
