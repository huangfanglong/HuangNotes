//! Plain text files.

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use serde_json::Value;

use crate::html::joins;
use crate::inline::{Line, Marks};
use crate::text::is_cjk;
use crate::{Imported, node, outline};

pub fn read(text: &str) -> Imported {
    outline::split(blocks(text), Imported::default())
}

/// The text of a file in whatever encoding it is. Many older Chinese, Japanese
/// and Vietnamese files are not in UTF-8, nor are the web pages Word saves.
pub fn decode(bytes: &[u8]) -> String {
    if let Some((encoding, length)) = Encoding::for_bom(bytes) {
        return encoding.decode_without_bom_handling(&bytes[length..]).0.into_owned();
    }
    let encoding = match bytes {
        [_, 0, _, 0, ..] => UTF_16LE,
        [0, _, 0, _, ..] => UTF_16BE,
        _ if is_nearly_utf8(bytes) => UTF_8,
        _ => declared_encoding(bytes).unwrap_or_else(|| {
            let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
            detector.feed(bytes, true);
            detector.guess(None, Utf8Detection::Deny)
        }),
    };
    encoding.decode_without_bom_handling(bytes).0.into_owned()
}

/// A few broken characters do not make a file one of another encoding. In those,
/// letters rarely look like the ones of UTF-8.
fn is_nearly_utf8(bytes: &[u8]) -> bool {
    let (mut good, mut broken) = (0, 0);
    for chunk in bytes.utf8_chunks() {
        good += chunk.valid().chars().filter(|c| !c.is_ascii()).count();
        broken += usize::from(!chunk.invalid().is_empty());
    }
    broken == 0 || good >= broken * 4
}

/// The encoding that a web page or an XML file names at its start.
fn declared_encoding(bytes: &[u8]) -> Option<&'static Encoding> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_ascii_lowercase();
    let after = ["charset=", "encoding="]
        .iter()
        .find_map(|name| head.find(name).map(|at| head[at + name.len()..].trim_start_matches(['"', '\'', ' '])))?;
    let label = after.split(|c: char| !c.is_ascii_alphanumeric() && !"-_:".contains(c)).next()?;
    Encoding::for_label(label.as_bytes())
}

/// How a line follows the one before it.
enum Follows {
    /// It goes on after a line that was full.
    Joined(&'static str),
    /// The writer broke the line.
    Broken,
    Apart,
}

pub(crate) fn blocks(text: &str) -> Vec<Value> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let breaks = ['\n', '\x0b', '\x0c', '\u{85}', '\u{2028}', '\u{2029}'];
    let lines: Vec<&str> = text.split(breaks).map(str::trim_end).collect();
    let width = wrap_width(&lines);

    // Paragraphs with the number of empty lines before them.
    let mut paragraphs: Vec<(usize, Line)> = Vec::new();
    let mut empty = 0;
    let mut before = "";
    for text in lines {
        if text.is_empty() {
            empty += 1;
            continue;
        }
        let follows = if empty > 0 { Follows::Apart } else { follows(before, text, width) };
        match (follows, paragraphs.last_mut()) {
            (Follows::Joined(glue), Some((_, line))) => {
                line.text(glue, &Marks::default());
                line.text(text.trim_start(), &Marks::default());
            }
            (Follows::Broken, Some((_, line))) => {
                line.hard_break();
                line.text(text.trim_start(), &Marks::default());
            }
            _ => {
                let mut line = Line::default();
                line.text(text, &Marks::default());
                paragraphs.push((empty, line));
            }
        }
        empty = 0;
        before = text;
    }

    let usual = usual_gap(&paragraphs);
    let mut out = Vec::new();
    for (gap, mut line) in paragraphs {
        // More space than usual means something, most often a new scene.
        if gap > usual && !out.is_empty() {
            out.push(node("paragraph", None, Vec::new()));
        }
        out.push(node("paragraph", None, line.take()));
    }
    out
}

fn follows(before: &str, line: &str, width: Option<usize>) -> Follows {
    let Some(width) = width else { return Follows::Apart };
    let full = is_full(before, line, width);
    let indented = |line: &str| line.starts_with([' ', '\t', '\u{3000}']);
    if before.is_empty() || indented(line) && !(full && indented(before)) {
        return Follows::Apart;
    }
    if !full {
        return Follows::Broken;
    }
    let (last, first) = (before.chars().next_back(), line.trim_start().chars().next());
    let hyphen = matches!(last, Some('-' | '—')) && !before.ends_with(" -");
    Follows::Joined(if hyphen || joins(last, first) { "" } else { " " })
}

/// Whether the first word of the next line had no more room on this one.
fn is_full(line: &str, next: &str, width: usize) -> bool {
    let word = next.trim_start();
    let end = word.find(|c: char| c.is_whitespace() || is_cjk(c)).unwrap_or(word.len());
    columns(line) + 1 + columns(&word[..end]).max(1) >= width - width / 10
}

fn columns(text: &str) -> usize {
    text.chars().map(|c| if is_cjk(c) || ('\u{3000}'..='\u{303f}').contains(&c) { 2 } else { 1 }).sum()
}

/// The width at which the lines of a file were broken. `None` when every line
/// is a paragraph.
fn wrap_width(lines: &[&str]) -> Option<usize> {
    let mut widths: Vec<usize> = lines.iter().filter(|line| !line.is_empty()).map(|line| columns(line)).collect();
    widths.sort_unstable();
    let width = *widths.get(widths.len() * 98 / 100)?;
    let pairs = lines.windows(2).filter(|pair| !pair[0].is_empty() && !pair[1].is_empty());
    let (mut full, mut all) = (0, 0);
    for pair in pairs {
        all += 1;
        full += usize::from(is_full(pair[0], pair[1], width));
    }
    ((40..=130).contains(&width) && all > 3 && full * 10 >= all * 6).then_some(width)
}

/// The number of empty lines that most often stands between two paragraphs.
fn usual_gap(paragraphs: &[(usize, Line)]) -> usize {
    let mut counts = [0usize; 8];
    for (gap, _) in paragraphs.iter().skip(1) {
        counts[(*gap).min(7)] += 1;
    }
    let most = counts.iter().max().copied().unwrap_or(0);
    counts.iter().position(|&count| count == most).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;

    fn paragraphs(text: &str) -> Vec<String> {
        blocks(text).iter().map(plain).collect()
    }

    #[test]
    fn joins_wrapped_lines() {
        let text = "\u{feff}The rain had fallen since noon, and by the time the ferry came in\r\n\
                    the whole harbour was the colour of slate. Nobody spoke. The well-\r\n\
                    known captain, who had crossed the strait a thousand times before,\r\n\
                    looked at the sky and said that he would not cross it that night.\r\n\
                    \r\n\
                    Roses are red,\r\n\
                    Violets are blue.\r\n\
                    \r\n\r\n\
                    She stayed where she was until the last of the passengers had gone\r\n\
                    ashore.\r\n";
        assert_eq!(
            paragraphs(text),
            [
                "The rain had fallen since noon, and by the time the ferry came in the whole \
                 harbour was the colour of slate. Nobody spoke. The well-known captain, who had \
                 crossed the strait a thousand times before, looked at the sky and said that he \
                 would not cross it that night.",
                "Roses are red,\nViolets are blue.",
                "",
                "She stayed where she was until the last of the passengers had gone ashore."
            ]
        );
    }

    #[test]
    fn joins_chinese_without_spaces() {
        let text = "　　夜深了，港口的灯一盏接一盏地熄灭，只剩下码头尽头那\n\
                    一盏还亮着。老船长坐在灯下，手里握着一封没有寄出的\n\
                    信，信纸已经发黄，边角也磨破了，可是他还是舍不得把\n\
                    它扔掉。\n　　“你还在等什么？”她问。\n　　他没有回答，只是把信\
                    折好，放进怀里，然后慢慢站起\n来，望着远处黑沉沉的海面。";
        let found = paragraphs(text);
        assert_eq!(found.len(), 3);
        assert!(found[0].starts_with("夜深了") && found[0].contains("那一盏还亮着"));
        assert_eq!(found[1], "“你还在等什么？”她问。");
        assert!(found[2].ends_with("慢慢站起来，望着远处黑沉沉的海面。"));
    }

    #[test]
    fn takes_every_line_as_a_paragraph_when_lines_differ() {
        let text = "“Who is it?”\nNo answer.\nShe went to the door and stood there for a while, \
                    listening to the rain, and to something under the rain that was not the rain, \
                    and then she turned the key and opened it.\nNobody.\n\nIn the morning the \
                    boat was gone.\nSo was he.";
        assert_eq!(paragraphs(text).len(), 7);
        assert_eq!(paragraphs(text)[4], "");
        assert_eq!(paragraphs("a\n\nb\n\nc"), ["a", "b", "c"]);
    }

    #[test]
    fn reads_other_encodings() {
        let chinese = "第一章　夜雨\n\n夜深了，港口的灯一盏接一盏地熄灭，只剩下码头尽头那一盏还亮着。他没有回答。";
        let vietnamese = "Trời đã sáng. Chị không trả lời, chỉ nhìn ra phía bến cảng, nơi những con tàu đang ngủ.";
        for (label, text) in [
            ("gb18030", chinese),
            ("big5", "夜深了，港口的燈一盞接一盞地熄滅，只剩下碼頭盡頭那一盞還亮著。"),
            ("windows-1252", "“Déjà vu,” she said — and left."),
        ] {
            let encoding = Encoding::for_label(label.as_bytes()).unwrap();
            assert_eq!(decode(&encoding.encode(text).0), text, "{label}");
        }
        // This one writes accents as characters of their own.
        let bytes = Encoding::for_label(b"windows-1258").unwrap();
        let split: String = unicode_normalization::UnicodeNormalization::nfd(vietnamese)
            .collect::<String>()
            .replace("a\u{302}", "â")
            .replace("a\u{306}", "ă")
            .replace("e\u{302}", "ê")
            .replace("o\u{302}", "ô")
            .replace("o\u{31b}", "ơ")
            .replace("u\u{31b}", "ư");
        let split = split.replace("a\u{323}\u{302}", "â\u{323}").replace("e\u{323}\u{302}", "ê\u{323}");
        let found = read(&decode(&bytes.encode(&split).0));
        assert_eq!(plain(&found.sections[0].doc), vietnamese);

        let wide: Vec<u8> = "\u{feff}Trời".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&wide), "Trời");
        assert_eq!(decode("Trời đã sáng".as_bytes()), "Trời đã sáng");
        let page = b"<meta charset=windows-1252><p>caf\xe9";
        assert!(decode(page).ends_with("café"));
        let mut broken = vietnamese.repeat(3).into_bytes();
        broken.push(0xFF);
        assert!(decode(&broken).starts_with(vietnamese));
        assert_eq!(decode(b"Tr\xe1\xbb\x9di \xc4\x91\xc3\xa3 s\xc3\xa1ng. \xff"), "Trời đã sáng. \u{fffd}");
    }

    #[test]
    fn splits_chapters() {
        let found = read("The Harbour\n\nChapter 1\n\nRain.\n\n***\n\nMore rain.\n\nChapter 2\n\nSun.");
        let titles: Vec<&str> = found.sections.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["", "Chapter 1", "Chapter 2"]);
        assert_eq!(found.sections[1].doc["content"][1]["type"], "horizontalRule");
        assert_eq!(read("").sections.len(), 1);
    }
}
