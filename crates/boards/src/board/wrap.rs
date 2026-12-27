//! Breaks text into lines. The boxes on a map are laid out before they are drawn, and
//! their lines have to be the same on every device and in every picture of the map.

use rune::text::segmenter::graphemes;

/// Tells how wide a text is.
pub type Width<'a> = &'a dyn Fn(&str) -> f64;

/// Han, Kana, Hangul and full-width signs. A line may break between any two.
pub fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x2E80..=0x9FFF | 0xA000..=0xA4CF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF
        | 0x20000..=0x3FFFF)
}

const NOT_FIRST: &str =
    "、。，．,.!！?？:：;；)）]］}｝」』】》〉〕…‥・ー々ぁぃぅぇぉっゃゅょァィゥェォッャュョ%％”’〜～\u{3099}\u{309A}";
const NOT_LAST: &str = "(（[［{｛「『【《〈〔“‘";

/// Spaces a line may break after, so none of the no-break kind.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200A}' | '\u{3000}')
}

/// Whether the text ends with a hyphen that stands inside a word.
fn ends_in_hyphen(text: &str) -> bool {
    let mut back = text.chars().rev();
    matches!(back.next(), Some('-' | '‐' | '–' | '—')) && back.next().is_some_and(char::is_alphanumeric)
}

fn may_break(before: &str, last: char, next: char) -> bool {
    if is_space(next) {
        false
    } else if is_space(last) {
        true
    } else if is_wide(last) || is_wide(next) {
        !NOT_FIRST.contains(next) && !NOT_LAST.contains(last)
    } else {
        ends_in_hyphen(before) && next.is_alphabetic()
    }
}

/// The parts of a line that have to stay together, each with the space after it.
fn pieces(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut last) = (0, None);
    for (at, next) in line.char_indices() {
        if last.is_some_and(|last| may_break(&line[start..at], last, next)) {
            out.push(&line[start..at]);
            start = at;
        }
        last = Some(next);
    }
    if start < line.len() {
        out.push(&line[start..]);
    }
    out
}

/// How much of a text fits, at least one letter. Accents stay on their letters.
fn fitting(text: &str, room: f64, width: Width) -> usize {
    let mut end = 0;
    for letter in graphemes(text) {
        let next = end + letter.len();
        if end > 0 && width(&text[..next]) > room {
            break;
        }
        end = next;
    }
    end
}

fn wrap_line(line: &str, room: f64, width: Width, out: &mut Vec<String>) {
    if width(line.trim_end()) <= room {
        return out.push(line.to_owned());
    }
    // Every line is one stretch of the text, so its ends say it all.
    let (mut start, mut end) = (0, 0);
    for piece in pieces(line) {
        let next = end + piece.len();
        if width(line[start..next].trim_end()) > room {
            if end > start {
                out.push(line[start..end].trim_end().to_owned());
            }
            start = end;
            while start < next && width(line[start..next].trim_end()) > room {
                let cut = start + fitting(&line[start..next], room, width);
                out.push(line[start..cut].to_owned());
                start = cut;
            }
        }
        end = next;
    }
    if end > start {
        out.push(line[start..end].to_owned());
    }
}

/// Lines no wider than `room`.
pub fn wrap(text: &str, room: f64, width: Width) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        wrap_line(line, room, width, &mut out);
    }
    out
}

/// Like `wrap`, but the lines come out about equally long.
pub fn balance(text: &str, room: f64, width: Width) -> Vec<String> {
    let mut best = wrap(text, room, width);
    if !(2..=6).contains(&best.len()) {
        return best;
    }
    let widest = text.split('\n').flat_map(pieces).map(|piece| width(piece.trim_end())).fold(0.0, f64::max);
    // Narrower than its longest word, the text would be cut inside that word.
    let (mut low, mut high) = ((room / 2.0).max(widest).min(room), room);
    while high - low > 3.0 {
        let half = (low + high) / 2.0;
        let lines = wrap(text, half, width);
        if lines.len() == best.len() {
            best = lines;
            high = half;
        } else {
            low = half;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten for a letter, twenty for a Han character, nothing for an accent.
    fn width(text: &str) -> f64 {
        let one = |c: char| match c {
            '\u{300}'..='\u{36F}' => 0.0,
            _ if is_wide(c) => 20.0,
            _ => 10.0,
        };
        text.chars().map(one).sum()
    }

    fn wrapped(text: &str, room: f64) -> Vec<String> {
        wrap(text, room, &width)
    }

    #[test]
    fn lines_break_at_spaces_and_drop_the_space_at_the_break() {
        assert_eq!(wrapped("the rain fell on the harbour", 140.0), ["the rain fell", "on the harbour"]);
    }

    #[test]
    fn the_lines_that_the_writer_made_are_kept() {
        assert_eq!(wrapped("one\n\ntwo", 100.0), ["one", "", "two"]);
    }

    #[test]
    fn han_characters_break_anywhere_but_before_a_comma_and_after_a_bracket() {
        assert_eq!(wrapped("天亮了，雨停了。", 60.0), ["天亮", "了，雨", "停了。"]);
        assert_eq!(wrapped("他说「再见」", 60.0), ["他说", "「再", "见」"]);
    }

    #[test]
    fn a_line_breaks_between_latin_words_and_han_characters() {
        assert_eq!(wrapped("第3章 The end", 60.0), ["第3章", "The", "end"]);
    }

    #[test]
    fn a_line_breaks_after_a_hyphen_inside_a_word_but_not_before_a_number() {
        assert_eq!(wrapped("half-built", 60.0), ["half-", "built"]);
        assert_eq!(wrapped("at -5 now", 60.0), ["at -5", "now"]);
    }

    #[test]
    fn a_word_that_is_too_long_is_cut_and_accents_stay_on_their_letters() {
        assert_eq!(wrapped("abcdefgh", 30.0), ["abc", "def", "gh"]);
        assert_eq!(wrapped("nghie\u{302}ng", 50.0), ["nghie\u{302}", "ng"]);
    }

    #[test]
    fn a_line_does_not_break_at_a_no_break_space() {
        assert_eq!(wrapped("page\u{A0}12 is", 70.0), ["page\u{A0}12", "is"]);
    }

    #[test]
    fn nothing_is_lost() {
        let text = "Mai Trần, người lái tàu – 船长 who-never-sleeps";
        let letters = |text: &str| text.split_whitespace().collect::<String>();
        assert_eq!(letters(&wrapped(text, 70.0).concat()), letters(text));
    }

    #[test]
    fn balanced_lines_are_even_without_adding_one() {
        assert_eq!(wrapped("she never went back to it", 220.0), ["she never went back to", "it"]);
        assert_eq!(balance("she never went back to it", 220.0, &width), ["she never went", "back to it"]);
    }

    #[test]
    fn balancing_never_cuts_a_word() {
        assert_eq!(balance("a incomprehensibilities b", 220.0, &width), ["a", "incomprehensibilities", "b"]);
        assert_eq!(balance("on incomprehensibility", 220.0, &width), ["on incomprehensibility"]);
    }
}
