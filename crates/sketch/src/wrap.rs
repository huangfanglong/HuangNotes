//! Where a line of text can be broken, and breaking it to a width: ported from
//! `textWrapping.ts` of Excalidraw 0.18 (MIT), which looks at the letters of Chinese,
//! Japanese and Korean more closely than most.

use rune::text::is_pictographic;

/// Gives the width of a line.
pub type Measure<'a> = &'a dyn Fn(&str) -> f64;

/// What counts as a space in JavaScript.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() && c != '\u{85}' || c == '\u{FEFF}'
}

/// An accent that belongs to the letter before.
fn is_accent(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20F0}' | '\u{3099}' | '\u{309A}')
}

fn opens(c: char) -> bool {
    "<([{".contains(c)
}
fn closes(c: char) -> bool {
    ">)]}.,:;!?…/".contains(c)
}
fn opens_east(c: char) -> bool {
    "（［｛〈《｟｢「『【〖〔〘〚＜〝".contains(c)
}
fn closes_east(c: char) -> bool {
    "）］｝〉》｠｣」』】〗〕〙〛＞。．，、〟‥？！：；・〜〞".contains(c)
}
fn is_currency(c: char) -> bool {
    "￥￦￡￠＄".contains(c)
}

/// A letter that stands for itself, so that a line can be broken at both sides.
pub fn is_east(c: char) -> bool {
    matches!(u32::from(c),
        // Han
        0x2E80..=0x2E99 | 0x2E9B..=0x2EF3 | 0x2F00..=0x2FD5 | 0x3005 | 0x3007 | 0x3021..=0x3029 | 0x3038..=0x303B
        | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFA6D | 0xFA70..=0xFAD9 | 0x16FE2..=0x16FE3 | 0x16FF0..=0x16FF1
        | 0x20000..=0x2FA1D | 0x30000..=0x323AF
        // Hiragana and Katakana
        | 0x3041..=0x3096 | 0x309D..=0x309F | 0x30A1..=0x30FA | 0x30FD..=0x30FF | 0x31F0..=0x31FF | 0x32D0..=0x32FE
        | 0x3300..=0x3357 | 0xFF66..=0xFF6F | 0xFF71..=0xFF9D | 0x1AFF0..=0x1B167 | 0x1F200
        // Hangul
        | 0x1100..=0x11FF | 0x302E..=0x302F | 0x3131..=0x318E | 0x3200..=0x321E | 0x3260..=0x327E | 0xA960..=0xA97C
        | 0xAC00..=0xD7A3 | 0xD7B0..=0xD7C6 | 0xD7CB..=0xD7FB | 0xFFA0..=0xFFBE | 0xFFC2..=0xFFC7 | 0xFFCA..=0xFFCF
        | 0xFFD2..=0xFFD7 | 0xFFDA..=0xFFDC
    ) || "｀＇＾〃〰〆＃＆＊＋－ー／＼＝｜￤〒￢￣".contains(c)
}

/// Whether a line can end between these two letters.
fn can_break(before: char, after: char) -> bool {
    if is_accent(after) {
        return false;
    }
    is_space(after)
        || is_space(before)
        || before == '-'
        || (is_east(after) || is_currency(after)) && !opens(before) && !opens_east(before)
        || is_east(before) && after != '-' && !closes(after) && !closes_east(after)
        || opens_east(after) && !opens_east(before) && !opens(before)
        || closes_east(before) && !closes_east(after) && !closes(after)
        || closes(before) && opens(after)
}

fn is_flag_letter(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

/// How many letters the emoji at the start has that belong together.
fn emoji(rest: &[char]) -> usize {
    let flag = |at: usize| rest.get(at..at + 2).is_some_and(|two| two.iter().all(|c| is_flag_letter(*c)));
    if flag(0) {
        return 2;
    }
    if !rest.first().is_some_and(|c| is_pictographic(*c)) {
        return 0;
    }
    // A colour of skin, a sign that it is a picture, or the tags of a flag.
    let joined = |at: usize| match rest.get(at) {
        Some('\u{1F3FB}'..='\u{1F3FF}') => 1,
        Some('\u{FE0F}') => 1 + usize::from(rest.get(at + 1) == Some(&'\u{20E3}')),
        Some('\u{E0020}'..='\u{E007E}') => {
            let tags = rest[at..].iter().take_while(|c| matches!(c, '\u{E0020}'..='\u{E007E}')).count();
            if rest.get(at + tags) == Some(&'\u{E007F}') { tags + 1 } else { 0 }
        }
        _ => 0,
    };
    let mut length = 1 + joined(1);
    while rest.get(length) == Some(&'\u{200D}') {
        if flag(length + 1) {
            length += 3;
        } else if rest.get(length + 1).is_some_and(|c| is_pictographic(*c) || c.is_ascii_digit()) {
            length += 2;
            length += joined(length);
        } else {
            break;
        }
    }
    length
}

/// The pieces that a line can be broken into.
pub fn pieces(line: &str) -> Vec<String> {
    let letters: Vec<char> = line.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut now = String::new();
    let mut at = 0;
    while at < letters.len() {
        let length = emoji(&letters[at..]);
        if length > 0 {
            if !now.is_empty() {
                out.push(std::mem::take(&mut now));
            }
            out.push(letters[at..at + length].iter().collect());
            at += length;
            continue;
        }
        if !now.is_empty() && can_break(letters[at - 1], letters[at]) {
            out.push(std::mem::take(&mut now));
        }
        now.push(letters[at]);
        at += 1;
    }
    if !now.is_empty() {
        out.push(now);
    }
    out
}

/// Letters with their accents.
fn letters(word: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in word.chars() {
        match out.last_mut() {
            Some(last) if is_accent(c) => last.push(c),
            _ => out.push(c.into()),
        }
    }
    out
}

/// A word that is longer than a line.
fn break_word(word: &str, measure: Measure, most: f64) -> Vec<String> {
    if emoji(&word.chars().collect::<Vec<_>>()) > 0 {
        return vec![word.into()];
    }
    let mut lines = Vec::new();
    let (mut line, mut width) = (String::new(), 0.0);
    for letter in letters(word) {
        let own = measure(&letter);
        if width + own <= most {
            line.push_str(&letter);
            width += own;
            continue;
        }
        if !line.is_empty() {
            lines.push(line);
        }
        (line, width) = (letter, own);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Without the spaces at the end that don't fit any longer.
fn trim(line: &str, measure: Measure, most: f64) -> String {
    if measure(line) <= most {
        return line.into();
    }
    let first = line.chars().next().map_or(0, char::len_utf8);
    let end = line.trim_end_matches(is_space).len();
    // Of nothing but spaces the first stays, unless there is no other.
    let end = if end == 0 && first < line.len() { first } else { end };
    let mut out = line[..end].to_owned();
    let mut width = measure(&out);
    for space in line[end..].chars() {
        width += measure(space.encode_utf8(&mut [0; 4]));
        if width > most {
            break;
        }
        out.push(space);
    }
    out
}

fn wrap_line(line: &str, measure: Measure, most: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let (mut now, mut width) = (String::new(), 0.0);
    for piece in pieces(line) {
        loop {
            let longer = format!("{now}{piece}");
            // Letters that stand for themselves don't move closer to others.
            let single = piece.encode_utf16().count() == 1;
            let wide = if single { width + measure(&piece) } else { measure(&longer) };
            if piece.chars().any(is_space) || wide <= most {
                (now, width) = (longer, wide);
                break;
            }
            if now.is_empty() {
                let mut parts = break_word(&piece, measure, most);
                now = parts.pop().unwrap_or_default();
                width = measure(&now);
                lines.extend(parts);
                break;
            }
            lines.push(now.trim_end_matches(is_space).to_owned());
            (now, width) = (String::new(), 0.0);
        }
    }
    if !now.is_empty() {
        lines.push(trim(&now, measure, most));
    }
    lines
}

/// Breaks a text so that no line is wider than this, if that is possible at all.
pub fn wrap(text: &str, measure: Measure, most: f64) -> String {
    if !most.is_finite() || most < 0.0 {
        return text.into();
    }
    let mut lines = Vec::new();
    for line in text.split('\n') {
        if measure(line) <= most {
            lines.push(line.to_owned());
        } else {
            lines.extend(wrap_line(line, measure, most));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten pixels for each letter, as in the reference that the expected lines are from.
    fn by_letters(text: &str) -> f64 {
        text.chars().count() as f64 * 10.0
    }

    #[test]
    fn lines_break_where_the_original_breaks_them() {
        let cases: serde_json::Value = serde_json::from_str(include_str!("../tests/original/wrap.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let (text, most) = (case["text"].as_str().unwrap(), case["width"].as_f64().unwrap());
            assert_eq!(wrap(text, &by_letters, most), case["wrapped"].as_str().unwrap(), "{text:?} to {most}");
        }
    }

    #[test]
    fn accents_stay_with_their_letters() {
        // Written with loose accents, as a Mac does it.
        assert_eq!(wrap("Vie\u{302}\u{323}t", &|text| letters(text).len() as f64, 3.0), "Vie\u{302}\u{323}\nt");
    }
}
