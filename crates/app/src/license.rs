//! Which license the app has, and which the parts by others in it. Both can be read in the
//! settings: the program is a single file, and gets passed on without those beside it.

use huangnotes_doc::markdown;
use serde_json::{Value, json};

const LICENSE: &str = include_str!("../../../LICENSE");
const PARTS: &str = include_str!("../../../THIRD_PARTY_NOTICES.md");

/// One of them as a document.
pub fn text(parts: bool) -> Value {
    if parts { markdown::parse(PARTS).0 } else { license() }
}

/// The lines of the license are broken by hand. What stands in the middle of one is a
/// heading, and so is a line with a number.
fn license() -> Value {
    let is_numbered = |line: &str| {
        let number = line.split_once(". ").map_or("", |(number, _)| number);
        !number.is_empty() && number.bytes().all(|letter| letter.is_ascii_digit())
    };
    let words = |text: &str| json!([{ "type": "text", "text": text }]);
    let blocks = LICENSE.split("\n\n").map(str::trim_end).filter(|block| !block.is_empty()).flat_map(|block| {
        let is_middle = block.trim_start_matches('\n').starts_with("          ");
        let lines: Vec<&str> = block.trim().split('\n').map(str::trim).collect();
        let (head, body) = match lines[..] {
            [head, ref body @ ..] if is_middle => (Some((2, head)), body.join(" ")),
            [head] if is_numbered(head) => (Some((3, head)), String::new()),
            _ => (None, lines.join(" ")),
        };
        let head =
            head.map(|(level, head)| json!({ "type": "heading", "attrs": { "level": level }, "content": words(head) }));
        let body = (!body.is_empty()).then(|| json!({ "type": "paragraph", "content": words(&body) }));
        [head, body].into_iter().flatten()
    });
    json!({ "type": "doc", "content": blocks.collect::<Vec<_>>() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use huangnotes_doc::text::plain;

    fn words(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn no_word_of_the_license_gets_lost() {
        let doc = text(false);
        assert_eq!(words(&plain(&doc)), words(LICENSE));
        let heads = doc["content"].as_array().unwrap().iter().filter(|block| block["type"] == "heading");
        let heads: Vec<String> = heads.map(plain).collect();
        assert_eq!((heads.len(), &*heads[0], &*heads[3]), (23, "GNU AFFERO GENERAL PUBLIC LICENSE", "0. Definitions."));
    }

    #[test]
    fn the_parts_by_others_are_all_there() {
        let text = plain(&text(true));
        let last = "OTHER DEALINGS IN THE FONT SOFTWARE.";
        let some = ["Gentium Book Plus", "Additional permission.", "rusqlite", last];
        assert!(some.iter().all(|part| text.contains(part)));
        assert!(!text.contains("scripts/notices.js"), "what is meant for the script is no text");
    }

    #[test]
    fn a_license_that_has_blocks_itself_stays_in_one_piece() {
        let doc = text(true);
        let mut blocks = doc["content"].as_array().unwrap().iter().map(plain);
        let pointers = blocks.find(|text| text.contains("Chromium Windows Cursor Bitmaps")).unwrap();
        assert!(pointers.contains("Copyright 2015 The Chromium Authors"));
        assert!(pointers.contains("EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."));
    }
}
