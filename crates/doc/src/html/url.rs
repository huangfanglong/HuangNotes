//! Addresses in imported files.

use base64::Engine;
use base64::alphabet;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use base64::engine::{DecodePaddingMode, general_purpose};

/// The scheme of an address in small letters, without the colon.
fn scheme(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once(':')?;
    let valid = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then(|| scheme.to_ascii_lowercase())
}

/// Browsers ignore line breaks and tabs in an address, and spaces around it.
fn clean(url: &str) -> String {
    url.trim_matches(|c: char| c.is_whitespace() || c.is_control())
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect()
}

/// An address that a link in a document may have. A relative one needs `base`.
pub(crate) fn link(url: &str, base: Option<&str>) -> Option<String> {
    let url = clean(url);
    match scheme(&url).as_deref() {
        Some("http" | "https" | "mailto") => Some(url),
        Some("note") => {
            let id = &url["note:".len()..];
            let valid = id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
            (valid && !id.is_empty()).then_some(url)
        }
        Some(_) => None,
        None => absolute(&url, base).filter(|url| scheme(url).is_some()),
    }
}

/// The address of a picture, video or sound: `http`, `https`, `data` or
/// relative. Never a path of this computer or a script.
pub(crate) fn media(url: &str, base: Option<&str>) -> Option<String> {
    let url = clean(url);
    match scheme(&url).as_deref() {
        Some("http" | "https" | "data") => Some(url),
        Some(_) => None,
        None if url.is_empty() || url.starts_with('#') => None,
        None => absolute(&url, base),
    }
}

fn absolute(url: &str, base: Option<&str>) -> Option<String> {
    if url.starts_with("//") {
        let scheme = base.and_then(scheme).unwrap_or_else(|| "https".into());
        return Some(format!("{scheme}:{url}"));
    }
    let Some(base) = base else { return Some(url.to_owned()) };
    let (scheme, rest) = base.split_once("://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let path = match url.strip_prefix('/') {
        Some(path) => path.to_owned(),
        None if url.starts_with(['#', '?']) => {
            format!("{}{url}", path.split(['#', '?']).next().unwrap_or(""))
        }
        None => join(path.split(['#', '?']).next().unwrap_or(""), url),
    };
    Some(format!("{scheme}://{host}/{path}"))
}

/// Resolves a relative path against the file it stands in.
pub(crate) fn join(file: &str, relative: &str) -> String {
    let mut parts: Vec<&str> = match relative.strip_prefix('/') {
        Some(_) => Vec::new(),
        None => file.rsplit_once('/').map_or("", |(folder, _)| folder).split('/').collect(),
    };
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.retain(|part| !part.is_empty());
    parts.join("/")
}

/// Writes an address with nothing but the characters that one may have. Word
/// takes a file for damaged if a link in it has others.
pub(crate) fn encode(url: &str) -> String {
    // The name of a server keeps its letters, as in `https://bếncảng.vn`.
    let server = url.find("://").map_or(0, |at| at + 3);
    let path = url[server..].find(['/', '?', '#']).map_or(url.len(), |at| server + at);
    let mut out = String::with_capacity(url.len());
    for (at, c) in url.char_indices() {
        let is_code =
            c == '%' && url.as_bytes().get(at + 1..at + 3).is_some_and(|b| b.iter().all(u8::is_ascii_hexdigit));
        let in_server = (server..path).contains(&at) && c.is_alphanumeric();
        if is_code || in_server || c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=".contains(c) {
            out.push(c);
        } else {
            c.encode_utf8(&mut [0; 4]).bytes().for_each(|byte| out.push_str(&format!("%{byte:02X}")));
        }
    }
    out
}

/// Undoes `%20` and its like.
pub(crate) fn decode(text: &str) -> String {
    String::from_utf8_lossy(&decode_bytes(text)).into_owned()
}

fn decode_bytes(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let digit = |at: usize| bytes.get(at).and_then(|&b| (b as char).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], digit(at + 1), digit(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, ..) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

/// The media type and bytes in a `data:` address, if it holds media.
pub(crate) fn data(url: &str) -> Option<(String, Vec<u8>)> {
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let (kind, payload) = url.get("data:".len()..)?.split_once(',')?;
    let mut options = kind.split(';').map(str::trim);
    let mime = options.next()?.to_ascii_lowercase();
    if !["image/", "video/", "audio/"].iter().any(|kind| mime.starts_with(kind)) {
        return None;
    }
    let bytes = if options.any(|option| option.eq_ignore_ascii_case("base64")) {
        let mut encoded = decode_bytes(payload);
        encoded.retain(|byte| !byte.is_ascii_whitespace());
        LENIENT.decode(encoded).ok()?
    } else {
        decode_bytes(payload)
    };
    (!bytes.is_empty()).then_some((mime, bytes))
}

/// The bytes of a file as a `data:` address.
pub(crate) fn to_data(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", general_purpose::STANDARD.encode(bytes))
}

/// The last part of an address, for naming the file it leads to.
pub(crate) fn file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let path = path.split_once("://").map_or(path, |(_, rest)| rest.split_once('/').map_or("", |p| p.1));
    decode(path.rsplit(['/', '\\']).next().unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lets_only_safe_links_through() {
        for url in ["https://a.vn/x?y=1#z", "MAILTO:mai@example.com", "note:abc-1"] {
            assert_eq!(link(url, None).as_deref(), Some(url));
        }
        for url in [
            "javascript:alert(1)",
            " java\nscript:alert(1)",
            "\u{1}javascript:alert(1)",
            "data:text/html,<script>",
            "file:///C:/x",
            "vbscript:x",
            "note:../x",
            "/about",
            "#top",
            "",
        ] {
            assert_eq!(link(url, None), None, "{url}");
        }
        assert_eq!(link("//a.vn/x", None).as_deref(), Some("https://a.vn/x"));
    }

    #[test]
    fn resolves_against_a_base() {
        let base = Some("https://a.vn/blog/post/?p=1");
        for (url, want) in [
            ("img/1.png", "https://a.vn/blog/post/img/1.png"),
            ("../../../1.png", "https://a.vn/1.png"),
            ("/1.png", "https://a.vn/1.png"),
            ("//cdn.vn/1.png", "https://cdn.vn/1.png"),
            ("http://b.vn/1.png", "http://b.vn/1.png"),
        ] {
            assert_eq!(media(url, base).as_deref(), Some(want));
        }
        assert_eq!(media("files/a%20b.png", None).as_deref(), Some("files/a%20b.png"));
        assert_eq!(join("OEBPS/text/ch1.xhtml", "../images/a.png"), "OEBPS/images/a.png");
        assert_eq!(join("a.xhtml", "/b/../c.png"), "c.png");
    }

    #[test]
    fn reads_data_addresses() {
        assert_eq!(data("data:image/png;base64,AAEC").unwrap().1, [0, 1, 2]);
        assert_eq!(data("data:image/png;base64,AA%0AE").unwrap().1, [0, 1]);
        assert_eq!(data("data:image/svg+xml,%3Csvg/%3E").unwrap().1, b"<svg/>");
        assert_eq!(data("data:text/html;base64,AAEC"), None);
        assert_eq!(data("data:image/png;base64,!!"), None);
        assert_eq!(file_name("https://a.vn/x/t%C3%A0u.png?w=1"), "tàu.png");
        assert_eq!(file_name("https://a.vn"), "");
        assert_eq!(encode("https://bến.vn/tàu 1%20%zz<\">"), "https://bến.vn/t%C3%A0u%201%20%25zz%3C%22%3E");
        assert_eq!(encode("mailto:a b@c.vn%"), "mailto:a%20b@c.vn%25");
    }
}
