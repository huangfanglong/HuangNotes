//! An object as an ordinary mail message with one attachment.

use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use huangnotes_remote::{RemoteError, Result, valid_name};
use mail_parser::{DateTime, MessageParser, MimeHeaders};

/// Has a character that base64 lines don't use, so it can't occur in one.
const BOUNDARY: &str = "huangnotes_part";
const DOMAIN: &str = "huangnotes.local";
/// Bytes that fill one line of 76 base64 characters.
const LINE: usize = 57;

/// Servers may rebuild a message from its parts and drop header fields they
/// don't know. So the name is the subject, and the length is in the text.
pub fn pack(user: &str, name: &str, body: &[u8]) -> Vec<u8> {
    let address = if is_address(user) { user } else { "huangnotes@localhost" };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let date = DateTime::from_timestamp(now as i64).to_rfc822();
    let size = body.len();
    let head = format!(
        "From: <{address}>\r\n\
         To: <{address}>\r\n\
         Subject: {name}\r\n\
         Date: {date}\r\n\
         Message-ID: <{name}.{size}@{DOMAIN}>\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: multipart/mixed; boundary=\"{BOUNDARY}\"\r\n\
         \r\n\
         --{BOUNDARY}\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         \r\n\
         Encrypted HuangNotes data, {size} bytes. Don't delete this message, your notes are in it.\r\n\
         --{BOUNDARY}\r\n\
         Content-Type: application/octet-stream; name=\"{name}.bin\"\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-Disposition: attachment; filename=\"{name}.bin\"\r\n\
         \r\n"
    );
    let mut message = String::with_capacity(head.len() + size / LINE * 78 + 128);
    message.push_str(&head);
    for line in body.chunks(LINE) {
        STANDARD.encode_string(line, &mut message);
        message.push_str("\r\n");
    }
    message.push_str(&format!("--{BOUNDARY}--\r\n"));
    message.into_bytes()
}

/// Takes the object out of a message that the server may have rebuilt.
pub fn unpack(name: &str, message: &[u8]) -> Result<Vec<u8>> {
    let damaged = || RemoteError::Other(format!("The message with {name} is damaged."));
    let message = MessageParser::default().parse(message).ok_or_else(damaged)?;
    let file = format!("{name}.bin");
    let attachment = message
        .parts
        .iter()
        .find(|part| part.attachment_name() == Some(&file) && !part.is_encoding_problem)
        .ok_or_else(damaged)?;
    let body = attachment.contents();
    let mut sizes = message.parts.iter().filter_map(|part| stated_size(part.text_contents()?));
    if sizes.next().is_some_and(|size| size != body.len()) {
        return Err(damaged());
    }
    Ok(body.to_vec())
}

/// The number before the first " bytes".
fn stated_size(text: &str) -> Option<usize> {
    let (before, _) = text.split_once(" bytes")?;
    before.split_whitespace().next_back()?.parse().ok()
}

/// Reads name and size from the Subject and Message-ID fields. `None` if the
/// message isn't ours.
pub fn identify(fields: &[u8], message_size: u64) -> Option<(String, u64)> {
    let fields = MessageParser::default().parse_headers(fields)?;
    let name = fields.subject().map(str::trim).filter(|subject| valid_name(subject))?;
    let size = fields
        .message_id()
        .and_then(|id| id.strip_prefix(name)?.strip_prefix('.')?.split('@').next()?.parse().ok())
        // The server gave the message another ID. What is left is a guess.
        .unwrap_or(message_size * LINE as u64 / 78);
    Some((name.to_owned(), size))
}

fn is_address(user: &str) -> bool {
    let plain =
        |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_graphic() && !b"<>()[],;:\\\"@".contains(&b));
    user.split_once('@').is_some_and(|(local, domain)| plain(local) && plain(domain))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "hn1-p-0k3v9-000000000042.a";

    fn sample(size: usize) -> Vec<u8> {
        (0..size).map(|i| (i * 31 % 251) as u8).collect()
    }

    fn fields(message: &[u8]) -> Vec<u8> {
        let end = message.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        message[..end + 4].to_vec()
    }

    #[test]
    fn unpacks_what_it_packed() {
        for size in [0, 1, 56, 57, 58, 100_000] {
            let body = sample(size);
            let message = pack("ann@example.org", NAME, &body);
            assert_eq!(unpack(NAME, &message).unwrap(), body, "{size}");
            let found = identify(&fields(&message), message.len() as u64);
            assert_eq!(found, Some((NAME.to_owned(), size as u64)));
        }
    }

    #[test]
    fn is_a_proper_message() {
        let message = String::from_utf8(pack("ann@example.org", NAME, &sample(500))).unwrap();
        assert!(message.split("\r\n").all(|line| line.len() < 200 && !line.contains('\n')));
        let parsed = MessageParser::default().parse(message.as_bytes()).unwrap();
        assert_eq!(parsed.from().unwrap().first().unwrap().address(), Some("ann@example.org"));
        assert!(parsed.date().unwrap().is_valid());
        assert_eq!(parsed.attachment_count(), 1);
        assert!(parsed.body_text(0).unwrap().contains("500 bytes"));
    }

    #[test]
    fn a_login_that_is_no_address_stays_out_of_the_message() {
        for user in ["ann", "ann@", "ann@example.org>\r\nBcc: <eve@example.org", "a@b@c", ""] {
            let message = String::from_utf8(pack(user, NAME, b"x")).unwrap();
            assert!(message.starts_with("From: <huangnotes@localhost>\r\nTo: <huang"), "{user}");
        }
    }

    #[test]
    fn notices_missing_data() {
        let body = sample(5000);
        let message = pack("ann@example.org", NAME, &body);
        assert!(unpack(NAME, &message[..message.len() / 2]).is_err());
        // Whole lines are gone, which leaves valid base64.
        let text = String::from_utf8(message.clone()).unwrap();
        let mut lines: Vec<_> = text.split("\r\n").collect();
        lines.drain(30..40);
        assert!(unpack(NAME, lines.join("\r\n").as_bytes()).is_err());
        assert!(unpack("hn1-other", &message).is_err());
        assert!(unpack(NAME, b"").is_err());
    }

    #[test]
    fn finds_the_size_in_a_rewrapped_text() {
        for text in ["data, 12 bytes. Don't", "<p>data,\r\n12 bytes.</p>", "12 bytes and 7 bytes"] {
            assert_eq!(stated_size(text), Some(12), "{text}");
        }
        assert_eq!(stated_size("many bytes"), None);
        assert_eq!(stated_size("Sent from my phone"), None);
    }

    #[test]
    fn finds_name_and_size_in_rewritten_fields() {
        let rewritten = format!("Message-Id: <x7@mail.example>\r\nsubject:\r\n {NAME}\r\n\r\n");
        let (name, size) = identify(rewritten.as_bytes(), 78_000).unwrap();
        assert_eq!((name.as_str(), size), (NAME, 57_000));
        let encoded = format!("Subject: =?utf-8?Q?{NAME}?=\r\n\r\n");
        assert_eq!(identify(encoded.as_bytes(), 0).unwrap().0, NAME);
        for subject in ["Hello", "Re: hn1-a", "hn1-A", ""] {
            assert!(identify(format!("Subject: {subject}\r\n\r\n").as_bytes(), 9).is_none());
        }
        assert!(identify(b"", 9).is_none());
    }
}
