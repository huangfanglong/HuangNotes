//! Where the lines of justified text end. They are chosen all together, so that the spaces in
//! them are about as wide everywhere, and words are divided where that leaves gaps, with the
//! patterns of TeX. Rune could choose lines as well, but it only ends them between words.

use hypher::{Lang, hyphenate_bounded};

/// The hyphen of a divided word. Rune ends a line only where there is a space, and nobody
/// sees that one, because it is at the end of the line.
pub const HYPHEN: &str = "- ";
/// After a dash that the text has itself.
pub const NOTHING: &str = " ";

/// How much of their width spaces can gain in a good line, and lose in any.
const WIDER: f64 = 0.5;
pub const NARROWER: f64 = 0.2;
/// What it costs to divide a word, and more than that if two lines in a row end so, or the
/// one before the last. The numbers are TeX's.
const DIVIDED: f64 = 2_500.0;
const TWICE: f64 = 10_000.0;
const LATE: f64 = 5_000.0;

/// Shorter words stay whole, and so many letters stay together at both ends of the others.
const SHORTEST: usize = 6;
const ENDS: (usize, usize) = (2, 3);

/// Where a line ends and the next one begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    pub at: usize,
    /// What is put there. Between two words that is nothing.
    pub sign: &'static str,
}

/// How wide the letters of a text are.
pub struct Ruler {
    /// Where every byte stands, and where the text ends, if it is one long line.
    pub at: Vec<f32>,
    pub space: f32,
    pub hyphen: f32,
}

/// A place where a line can end.
struct Place {
    at: usize,
    sign: &'static str,
    costs: f64,
    /// How far the line before it reaches, and where the next one begins.
    ends: f64,
    begins: f64,
    /// How many spaces there are up to here, without and with the one at the end of the line.
    before: usize,
    after: usize,
}

/// The language whose patterns a text is divided by. A text that doesn't say is taken for
/// English, like the rest of the app.
fn patterns(language: Option<&str>, text: &str) -> Option<Lang> {
    let name = language.unwrap_or("en").split('-').next()?.to_ascii_lowercase();
    let lang = Lang::from_iso(name.as_bytes().try_into().ok()?)?;
    // Many texts are in another language than their note says, and Vietnamese or Czech words
    // must not be divided like English ones.
    let letters = text.chars().filter(|c| c.is_alphabetic());
    let (all, foreign) = letters.fold((0, 0), |(all, other), c| (all + 1, other + usize::from(!c.is_ascii())));
    (lang != Lang::English || foreign * 30 <= all).then_some(lang)
}

/// Chooses the lines of a text, the first of them as wide as `first`. Gives nothing if there is
/// only one, or a word is longer than a line. Spaces lose no more than `narrower` of their width.
pub fn divide(
    text: &str,
    language: Option<&str>,
    ruler: &Ruler,
    (first, rest): (f32, f32),
    narrower: f64,
) -> Option<Vec<Cut>> {
    let places = places(text, patterns(language, text), ruler);
    let space = f64::from(ruler.space.max(0.01));
    // What all lines up to a place cost, and where the last of them begins.
    let mut best: Vec<Option<(f64, usize)>> = vec![None; places.len()];
    best[0] = Some((0.0, 0));
    for (to, end) in places.iter().enumerate().skip(1) {
        let is_last = to + 1 == places.len();
        for from in (0..to).rev() {
            let start = &places[from];
            let room = f64::from(if from == 0 { first } else { rest });
            let spaces = end.before.saturating_sub(start.after) as f64 * space;
            let free = room - (end.ends - start.begins);
            if free < -spaces * narrower {
                break;
            }
            let Some((before, _)) = best[from] else { continue };
            // A single word leaves all of it as a gap. Even the worst lines differ, so that a
            // narrow column gets the best of them.
            let off = free / spaces.max(space);
            let bad = match off {
                _ if is_last && free >= 0.0 => 0.0,
                _ if off >= 0.0 => 100.0 * (off / WIDER).powi(3),
                _ => 100.0 * (off / -0.25).powi(3),
            };
            let twice = match (start.sign, end.sign) {
                (HYPHEN, HYPHEN) => TWICE,
                (HYPHEN, _) if is_last => LATE,
                _ => 0.0,
            };
            let cost = before + (10.0 + bad).powi(2) + end.costs + twice;
            if best[to].is_none_or(|(least, _)| cost < least) {
                best[to] = Some((cost, from));
            }
        }
    }
    let mut cuts = Vec::new();
    let mut at = places.len() - 1;
    while at > 0 {
        at = best[at]?.1;
        if at > 0 {
            cuts.push(Cut { at: places[at].at, sign: places[at].sign });
        }
    }
    cuts.reverse();
    (!cuts.is_empty()).then_some(cuts)
}

fn places(text: &str, lang: Option<Lang>, ruler: &Ruler) -> Vec<Place> {
    let x = |at: usize| f64::from(ruler.at[at]);
    let mut out = vec![Place { at: 0, sign: "", costs: 0.0, ends: x(0), begins: x(0), before: 0, after: 0 }];
    let mut spaces = 0;
    let mut words = Vec::new();
    let mut at = 0;
    for word in text.split(' ') {
        if !word.is_empty() {
            words.push(at..at + word.len());
        }
        at += word.len() + 1;
    }
    for (number, word) in words.iter().enumerate() {
        if let Some(before) = number.checked_sub(1).map(|before| words[before].end) {
            let after = spaces + word.start - before;
            let (at, ends, begins) = (word.start, x(before), x(word.start));
            out.push(Place { at, sign: "", costs: 0.0, ends, begins, before: spaces, after });
            spaces = after;
        }
        let mut inside = after_dashes(&text[word.clone()]);
        // The last word would stand on the last line with only a part of it.
        if let Some(lang) = lang.filter(|_| number + 1 < words.len()) {
            inside.extend(syllables(&text[word.clone()], lang).into_iter().map(|at| (at, HYPHEN, DIVIDED)));
        }
        inside.sort_by_key(|(at, ..)| *at);
        for (at, sign, costs) in inside {
            let at = word.start + at;
            let ends = x(at) + if sign == HYPHEN { f64::from(ruler.hyphen) } else { 0.0 };
            out.push(Place { at, sign, costs, ends, begins: x(at), before: spaces, after: spaces });
        }
    }
    let end = words.last().map_or(0, |word| word.end);
    let ends = x(end);
    out.push(Place { at: text.len(), sign: "", costs: 0.0, ends, begins: ends, before: spaces, after: spaces });
    out
}

/// Places after the dashes in a word, where a line can end as well.
fn after_dashes(word: &str) -> Vec<(usize, &'static str, f64)> {
    let letters: Vec<(usize, char)> = word.char_indices().collect();
    let three = letters.windows(3).map(|three| (three[0].1, three[1], three[2].1));
    let found = three.filter_map(|(before, (at, dash), after)| {
        let opens = after.is_alphanumeric() || matches!(after, '“' | '‘' | '«' | '„' | '"');
        match dash {
            '—' | '–' if opens => Some((at + dash.len_utf8(), NOTHING, 0.0)),
            '-' if before.is_alphabetic() && after.is_alphabetic() => Some((at + 1, NOTHING, DIVIDED)),
            _ => None,
        }
    });
    found.collect()
}

/// Where the words in a piece without spaces can be divided. Names stay whole, and so do words
/// with an apostrophe.
fn syllables(piece: &str, lang: Lang) -> Vec<usize> {
    let is_part = |c: char| c.is_alphabetic() || matches!(c, '\'' | '’');
    let mut out = Vec::new();
    let mut at = 0;
    for word in piece.split_inclusive(|c| !is_part(c)) {
        let start = at;
        at += word.len();
        let word = word.trim_end_matches(|c| !is_part(c)).trim_matches(['\'', '’']);
        let start = start + piece[start..at].find(word).unwrap_or(0);
        let capital = word.chars().next().is_some_and(char::is_uppercase) && lang != Lang::German;
        let odd = word.chars().skip(1).any(|c| c.is_uppercase() || !c.is_alphabetic());
        if capital || odd || word.chars().count() < SHORTEST {
            continue;
        }
        let (left, right) = lang.bounds();
        let mut end = start;
        for part in hyphenate_bounded(word, lang, left.max(ENDS.0), right.max(ENDS.1)) {
            end += part.len();
            if end < start + word.len() {
                out.push(end);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter one wide, also the space.
    fn even(text: &str) -> Ruler {
        let before = |at: usize| text.char_indices().take_while(|(i, _)| *i < at).count();
        Ruler { at: (0..=text.len()).map(|at| before(at) as f32).collect(), space: 1.0, hyphen: 1.0 }
    }

    /// The lines of a text in which every letter is as wide.
    fn lines(text: &str, language: Option<&str>, width: usize) -> Vec<String> {
        let width = (width as f32, width as f32);
        let cuts = divide(text, language, &even(text), width, NARROWER).unwrap_or_default();
        let (mut from, mut out) = (0, Vec::new());
        for cut in cuts {
            out.push(text[from..cut.at].trim_end().to_owned() + cut.sign.trim_end());
            from = cut.at;
        }
        out.push(text[from..].to_owned());
        out
    }

    #[test]
    fn words_are_divided_where_lines_would_have_gaps() {
        let text = "She said that the understanding between them had gone.";
        assert_eq!(lines(text, Some("en"), 24), ["She said that the un-", "derstanding between them", "had gone."]);
        // Where every line is full anyway, nothing is.
        assert_eq!(lines("sand and salt from ropes", None, 13), ["sand and salt", "from ropes"]);
    }

    #[test]
    fn a_narrow_column_is_filled_as_well_as_it_can_be() {
        let text = "The understanding between them had disappeared without either of them noticing.";
        for width in 12..24 {
            let lines = lines(text, Some("en"), width);
            let short = |line: &String| line.chars().count() * 2 < width;
            assert!(!lines[..lines.len() - 1].iter().any(short), "{width}: {lines:?}");
        }
    }

    #[test]
    fn languages_have_their_own_patterns() {
        let parts = |word: &str, lang: Lang| {
            let mut from = 0;
            let mut out: Vec<&str> = Vec::new();
            for at in syllables(word, lang) {
                out.push(&word[from..at]);
                from = at;
            }
            out.push(&word[from..]);
            out.join("-")
        };
        assert_eq!(parts("extensive", Lang::English), "ex-ten-sive");
        assert_eq!(parts("“wonderful,”", Lang::English), "“won-der-ful,”");
        assert_eq!(parts("Schifffahrt", Lang::German), "Schiff-fahrt");
        // Names, short words and those with an apostrophe stay whole.
        for word in ["Harbourmaster", "salty", "couldn’t", "HarperCollins", "1880s"] {
            assert_eq!(parts(word, Lang::English), word);
        }
        assert_eq!(patterns(Some("de-AT"), "Der Hafen"), Some(Lang::German));
        assert_eq!(patterns(None, "The harbour"), Some(Lang::English));
        for (language, text) in
            [(Some("vi"), "Trời mưa"), (None, "Đêm ấy trời đổ mưa"), (Some("zh-Hans"), "雨下了一夜")]
        {
            assert_eq!(patterns(language, text), None);
        }
    }

    #[test]
    fn a_line_can_end_after_a_dash() {
        let after = |word: &'static str| after_dashes(word).into_iter().map(|(at, ..)| &word[..at]).collect::<Vec<_>>();
        assert_eq!(after("morning—and"), ["morning—"]);
        assert_eq!(after("well-known"), ["well-"]);
        assert!(after("“Wait—”").is_empty() && after("-5").is_empty() && after("1880-90").is_empty());
        let text = "He waited until morning—and nobody came at all.";
        let cuts = divide(text, Some("vi"), &even(text), (24.0, 24.0), NARROWER).unwrap();
        assert_eq!(cuts[0], Cut { at: text.find("and").unwrap(), sign: NOTHING });
    }

    #[test]
    fn a_text_that_does_not_fit_is_left_alone() {
        let address = "https://example.org/a-very/long/address";
        assert_eq!(divide(address, None, &even(address), (10.0, 10.0), NARROWER), None);
        assert_eq!(divide("", None, &even(""), (10.0, 10.0), NARROWER), None);
    }
}
