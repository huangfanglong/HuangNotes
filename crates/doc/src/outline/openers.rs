//! Lines that open a part or a chapter, for texts whose headings are not marked.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Longest line, in characters, that can be a heading nobody marked as one.
const MAX_LINE: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Rank {
    Volume,
    Part,
    Chapter,
    /// Prologues and interludes: beside the chapters around them.
    Between,
    /// Epilogues and what follows them: outside any part.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Opener {
    pub rank: Rank,
    /// "Chapter 3" and nothing else.
    pub bare: bool,
}

/// A line that opens something, taken apart.
pub(super) struct Found<'a> {
    pub rank: Rank,
    pub number: Option<u32>,
    /// What follows "Chapter 3".
    pub title: &'a str,
}

/// Words that open something when a number follows, without accents.
const NUMBERED: &[(&str, Rank)] = &[
    ("book", Rank::Volume),
    ("volume", Rank::Volume),
    ("vol", Rank::Volume),
    ("quyen", Rank::Volume),
    ("tap", Rank::Volume),
    ("part", Rank::Part),
    ("act", Rank::Part),
    ("phan", Rank::Part),
    ("partie", Rank::Part),
    ("teil", Rank::Part),
    ("parte", Rank::Part),
    ("chapter", Rank::Chapter),
    ("chap", Rank::Chapter),
    ("ch", Rank::Chapter),
    ("canto", Rank::Chapter),
    ("episode", Rank::Chapter),
    ("chuong", Rank::Chapter),
    ("hoi", Rank::Chapter),
    ("chapitre", Rank::Chapter),
    ("kapitel", Rank::Chapter),
    ("capitulo", Rank::Chapter),
    ("capitolo", Rank::Chapter),
    ("interlude", Rank::Between),
    ("ngoai truyen", Rank::Between),
    ("phien ngoai", Rank::Between),
    ("appendix", Rank::End),
    ("phu luc", Rank::End),
];

/// Names that open something by themselves, without accents.
const NAMED: &[(&str, Rank)] = &[
    ("prologue", Rank::Between),
    ("prolog", Rank::Between),
    ("interlude", Rank::Between),
    ("intermission", Rank::Between),
    ("preface", Rank::Between),
    ("foreword", Rank::Between),
    ("introduction", Rank::Between),
    ("dedication", Rank::Between),
    ("epigraph", Rank::Between),
    ("mo dau", Rank::Between),
    ("loi mo dau", Rank::Between),
    ("loi noi dau", Rank::Between),
    ("loi tua", Rank::Between),
    ("loi dan", Rank::Between),
    ("dan nhap", Rank::Between),
    ("khuc dao dau", Rank::Between),
    ("ngoai truyen", Rank::Between),
    ("phien ngoai", Rank::Between),
    ("epilogue", Rank::End),
    ("epilog", Rank::End),
    ("afterword", Rank::End),
    ("postscript", Rank::End),
    ("coda", Rank::End),
    ("appendix", Rank::End),
    ("acknowledgements", Rank::End),
    ("acknowledgments", Rank::End),
    ("author's note", Rank::End),
    ("about the author", Rank::End),
    ("vi thanh", Rank::End),
    ("doan ket", Rank::End),
    ("hoi ket", Rank::End),
    ("phan ket", Rank::End),
    ("loi ket", Rank::End),
    ("loi bat", Rank::End),
    ("loi cam on", Rank::End),
    ("phu luc", Rank::End),
];

/// What 第一… counts. Longer units come before the ones they contain.
const UNITS: &[(&str, Rank)] = &[
    ("部分", Rank::Part),
    ("部", Rank::Volume),
    ("卷", Rank::Part),
    ("篇", Rank::Part),
    ("集", Rank::Part),
    ("幕", Rank::Part),
    ("부", Rank::Part),
    ("권", Rank::Part),
    ("章", Rank::Chapter),
    ("回", Rank::Chapter),
    ("節", Rank::Chapter),
    ("节", Rank::Chapter),
    ("話", Rank::Chapter),
    ("话", Rank::Chapter),
    ("夜", Rank::Chapter),
    ("折", Rank::Chapter),
    ("장", Rank::Chapter),
    ("화", Rank::Chapter),
    ("회", Rank::Chapter),
    ("季", Rank::Part),
    ("巻", Rank::Part),
    ("編", Rank::Part),
    ("编", Rank::Part),
];

const HAN_NAMED: &[(&str, Rank)] = &[
    ("序章", Rank::Between),
    ("序幕", Rank::Between),
    ("序言", Rank::Between),
    ("自序", Rank::Between),
    ("楔子", Rank::Between),
    ("引子", Rank::Between),
    ("引言", Rank::Between),
    ("前言", Rank::Between),
    ("前書き", Rank::Between),
    ("まえがき", Rank::Between),
    ("プロローグ", Rank::Between),
    ("프롤로그", Rank::Between),
    ("幕间", Rank::Between),
    ("幕間", Rank::Between),
    ("间章", Rank::Between),
    ("間章", Rank::Between),
    ("断章", Rank::Between),
    ("斷章", Rank::Between),
    ("閑話", Rank::Between),
    ("番外篇", Rank::Between),
    ("番外編", Rank::Between),
    ("番外", Rank::Between),
    ("外传", Rank::Between),
    ("外傳", Rank::Between),
    ("外伝", Rank::Between),
    ("尾声", Rank::End),
    ("尾聲", Rank::End),
    ("终章", Rank::End),
    ("終章", Rank::End),
    ("终幕", Rank::End),
    ("終幕", Rank::End),
    ("后记", Rank::End),
    ("後記", Rank::End),
    ("あとがき", Rank::End),
    ("エピローグ", Rank::End),
    ("에필로그", Rank::End),
    ("附录", Rank::End),
];

const SEPARATORS: &str = ":：.．-–—―|/·•(（[【「『《<“\"‘~～";

pub(super) fn opener(line: &str) -> Option<Opener> {
    take_apart(line).map(|found| Opener { rank: found.rank, bare: is_bare(found.title) })
}

pub(super) fn take_apart(line: &str) -> Option<Found<'_>> {
    let line = line.trim();
    if line.chars().take(MAX_LINE + 1).count() > MAX_LINE || is_contents_line(line) {
        return None;
    }
    han(line).or_else(|| numbered(line)).or_else(|| named(line))
}

/// "The Storm ........ 12"
fn is_contents_line(line: &str) -> bool {
    let before = line.trim_end_matches(|c: char| c.is_ascii_digit());
    before.len() < line.len() && (before.ends_with('\t') || before.trim_end().ends_with("...") || before.ends_with('…'))
}

fn numbered(line: &str) -> Option<Found<'_>> {
    NUMBERED.iter().find_map(|&(name, rank)| {
        let rest = strip_words(line, name)?.trim_start_matches([' ', '\u{a0}', '.', '#', '\t']);
        // "Chapter the First", "Phần thứ nhất", "Chương số 5".
        let rest = ["the", "thu", "so", "no"]
            .iter()
            .find_map(|word| strip_words(rest, word))
            .map_or(rest, |rest| rest.trim_start_matches([' ', '\u{a0}', '.']));
        let (value, title) = number(rest).or_else(|| letter(rest))?;
        title_follows(title).then_some(Found { rank, number: Some(value), title })
    })
}

fn named(line: &str) -> Option<Found<'_>> {
    NAMED.iter().find_map(|&(name, rank)| {
        let title = strip_words(line, name)?;
        title_follows(title).then_some(Found { rank, number: None, title })
    })
}

fn han(line: &str) -> Option<Found<'_>> {
    if let Some(rest) = line.strip_prefix(['第', '제']) {
        let (value, rest) = digits(rest.trim_start()).or_else(|| han_number(rest.trim_start()))?;
        let rest = rest.trim_start();
        let (unit, rank) = UNITS.iter().find(|(unit, _)| rest.starts_with(unit))?;
        let title = &rest[unit.len()..];
        // 第三章风暴 is a heading. 第三回合开始了。 and 第一节课 are not.
        let attached = matches!(*unit, "章" | "卷") && !title.contains(['，', '。', '、', ',']);
        return (title_follows(title) || attached).then_some(Found { rank: *rank, number: Some(value), title });
    }
    if matches!(line, "序" | "跋") {
        return Some(Found { rank: Rank::Between, number: None, title: "" });
    }
    HAN_NAMED.iter().find_map(|&(name, rank)| {
        let rest = line.strip_prefix(name)?;
        let number = digits(rest).or_else(|| han_number(rest));
        let title = number.map_or(rest, |(_, rest)| rest);
        title_follows(title).then_some(Found { rank, number: number.map(|(value, _)| value), title })
    })
}

fn is_gap(c: char) -> bool {
    c.is_whitespace() || SEPARATORS.contains(c)
}

fn is_bare(rest: &str) -> bool {
    rest.chars().all(is_gap)
}

/// Whether the words after "Chapter 3" are its title and not the rest of a
/// sentence, as in "Chapter 3 was hard to write."
fn title_follows(rest: &str) -> bool {
    let title = rest.trim_start_matches(is_gap);
    let gap = &rest[..rest.len() - title.len()];
    let Some(first) = title.chars().next() else { return true };
    if gap.is_empty() {
        return false;
    }
    if gap.contains([':', '：', '|', '\t', '\n']) {
        return true;
    }
    if is_sentence(title) && !is_capitalised(title) {
        return false;
    }
    !gap.trim().is_empty() || !first.is_lowercase()
}

fn is_sentence(text: &str) -> bool {
    text.trim_end_matches(['”', '"', '’', '\'', ')', '」', '』'])
        .ends_with(['.', '!', '?', '…', ',', ';', '。', '！', '？', '，', '；'])
}

/// At least half of the words begin with a capital, or have none to begin with.
fn is_capitalised(text: &str) -> bool {
    let firsts = text.split_whitespace().filter_map(|word| word.chars().find(|c| c.is_alphabetic()));
    let (mut lower, mut other) = (0, 0);
    for c in firsts {
        if c.is_lowercase() { lower += 1 } else { other += 1 }
    }
    lower <= other
}

/// Lower case without accents, however they are encoded.
fn fold(text: &str) -> String {
    text.nfd()
        .filter(|&c| !is_combining_mark(c))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'đ' => 'd',
            '’' => '\'',
            _ => c,
        })
        .collect()
}

fn split_word(text: &str) -> (&str, &str) {
    let end = text
        .find(|c: char| !(c.is_alphabetic() || is_combining_mark(c) || matches!(c, '\'' | '’')))
        .unwrap_or(text.len());
    text.split_at(end)
}

/// The text after `name`, whose words are given folded.
fn strip_words<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = text;
    for want in name.split(' ') {
        let (word, after) = split_word(rest.trim_start());
        // Cheap test first: folding allocates.
        if word.len() < want.len() || word.len() > want.len() * 5 || fold(word) != want {
            return None;
        }
        rest = after;
    }
    Some(rest)
}

/// Reads a number in digits, Roman numerals or words, with the text after it.
pub(super) fn number(text: &str) -> Option<(u32, &str)> {
    digits(text).or_else(|| han_number(text)).or_else(|| roman(text)).or_else(|| words(text))
}

fn digits(text: &str) -> Option<(u32, &str)> {
    let digit = |c: char| match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        '０'..='９' => Some(c as u32 - '０' as u32),
        _ => None,
    };
    let rest = text.trim_start_matches(|c| digit(c).is_some());
    if rest.len() == text.len() {
        return None;
    }
    let value = text[..text.len() - rest.len()]
        .chars()
        .filter_map(digit)
        .fold(0u32, |value, d| value.saturating_mul(10).saturating_add(d));
    // "Chapter 12b"
    let mut after = rest.chars();
    let rest = match after.next() {
        Some('a'..='z' | 'A'..='Z') if !after.next().is_some_and(char::is_alphanumeric) => &rest[1..],
        _ => rest,
    };
    Some((value, rest))
}

fn han_number(text: &str) -> Option<(u32, &str)> {
    let (mut total, mut unit, mut end) = (0u32, 0u32, 0);
    for (at, c) in text.char_indices() {
        let digit = "〇一二三四五六七八九".chars().position(|d| d == c);
        match (c, digit) {
            (_, Some(d)) => unit = unit.saturating_mul(10).saturating_add(d as u32),
            ('零', _) => unit = unit.saturating_mul(10),
            ('两' | '兩', _) => unit = 2,
            ('十' | '百' | '千', _) => {
                let scale = [('十', 10), ('百', 100), ('千', 1000)];
                let scale = scale.iter().find(|s| s.0 == c).map_or(1, |s| s.1);
                total = total.saturating_add(unit.max(1).saturating_mul(scale));
                unit = 0;
            }
            ('廿', _) => total = total.saturating_add(20),
            _ => break,
        }
        end = at + c.len_utf8();
    }
    (end > 0).then(|| (total.saturating_add(unit), &text[end..]))
}

fn roman(text: &str) -> Option<(u32, &str)> {
    let (word, rest) = split_word(text);
    // "MIX" and "I" are words too, so small letters count only up to x.
    if !(word.chars().all(|c| "IVXLCDM".contains(c)) || word.chars().all(|c| "ivx".contains(c))) {
        return None;
    }
    let word = word.to_ascii_uppercase();
    let mut value = 0;
    let mut left = word.as_str();
    for (numeral, worth) in super::ROMAN {
        while let Some(after) = left.strip_prefix(numeral) {
            value += worth;
            left = after;
        }
    }
    (left.is_empty() && value > 0 && super::to_roman(value) == word).then_some((value, rest))
}

/// "Part A"
fn letter(text: &str) -> Option<(u32, &str)> {
    let (word, rest) = split_word(text);
    match word.as_bytes() {
        [c @ b'A'..=b'Z'] => Some(((c - b'A') as u32 + 1, rest)),
        _ => None,
    }
}

const WORDS: &[(&str, u32)] = &[
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    ("thirteen", 13),
    ("fourteen", 14),
    ("fifteen", 15),
    ("sixteen", 16),
    ("seventeen", 17),
    ("eighteen", 18),
    ("nineteen", 19),
    ("twenty", 20),
    ("thirty", 30),
    ("forty", 40),
    ("fifty", 50),
    ("sixty", 60),
    ("seventy", 70),
    ("eighty", 80),
    ("ninety", 90),
    ("hundred", 100),
    ("first", 1),
    ("second", 2),
    ("third", 3),
    ("fourth", 4),
    ("fifth", 5),
    ("sixth", 6),
    ("seventh", 7),
    ("eighth", 8),
    ("ninth", 9),
    ("tenth", 10),
    ("eleventh", 11),
    ("twelfth", 12),
    ("mot", 1),
    ("hai", 2),
    ("ba", 3),
    ("bon", 4),
    ("tu", 4),
    ("nam", 5),
    ("lam", 5),
    ("sau", 6),
    ("bay", 7),
    ("tam", 8),
    ("chin", 9),
    ("muoi", 10),
    ("nhat", 1),
    ("nhi", 2),
    ("tram", 100),
    ("un", 1),
    ("deux", 2),
    ("trois", 3),
    ("eins", 1),
    ("zwei", 2),
    ("drei", 3),
];

/// "twenty-one", "one hundred and five", "hai mươi mốt"
fn words(text: &str) -> Option<(u32, &str)> {
    let value = |word: &str| WORDS.iter().find(|w| w.0 == word).map(|w| w.1);
    let mut total: Option<u32> = None;
    let mut rest = text;
    loop {
        let start = rest.strip_prefix('-').unwrap_or_else(|| rest.trim_start_matches([' ', '\u{a0}']));
        let (mut word, mut after) = split_word(start);
        if total.is_some() && matches!(fold(word).as_str(), "and" | "linh" | "le") {
            (word, after) = split_word(after.trim_start());
        }
        let Some(value) = value(&fold(word)) else { break };
        total = Some(match (total.unwrap_or(0), value) {
            // "hai mươi" is two tens.
            (before @ 1..=9, 10) => before * 10,
            (before, 100) => before.max(1).saturating_mul(100),
            (before, value) => before.saturating_add(value),
        });
        rest = after;
    }
    total.map(|total| (total, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_numbers() {
        for (text, value, rest) in [
            ("12", 12, ""),
            ("１２：", 12, "："),
            ("7b", 7, ""),
            ("XIV.", 14, "."),
            ("iv", 4, ""),
            ("Twenty-One", 21, ""),
            ("one hundred and five more", 105, " more"),
            ("Hai mươi mốt", 21, ""),
            ("mười hai", 12, ""),
            ("mu\u{31b}o\u{31b}\u{300}i", 10, ""),
            ("二十三章", 23, "章"),
            ("一百零五", 105, ""),
            ("二〇", 20, ""),
        ] {
            assert_eq!(number(text), Some((value, rest)), "{text}");
        }
        for text in ["", "of", "IIII", "mix", "house"] {
            assert_eq!(number(text), None, "{text}");
        }
    }

    #[test]
    fn knows_openers() {
        use Rank::*;
        for (line, rank, bare) in [
            ("Chapter 1", Chapter, true),
            ("CHAPTER TWENTY-ONE", Chapter, true),
            ("Chapter One: the storm breaks.", Chapter, false),
            ("Chapter 3 The Storm", Chapter, false),
            ("Chapter 7 Who Goes There?", Chapter, false),
            ("CHAPTER I. Down the Rabbit-Hole", Chapter, false),
            ("Chapter 4 — a quiet house", Chapter, false),
            ("Chapter 4—The Quiet House", Chapter, false),
            ("Chapter the First", Chapter, true),
            ("Part Two", Part, true),
            ("PART I", Part, true),
            ("Part A", Part, true),
            ("Book Three: Winter", Volume, false),
            ("Prologue", Between, true),
            ("PROLOGUE — 1889", Between, false),
            ("Interlude 2", Between, true),
            ("Epilogue.", End, true),
            ("Author’s Note", End, true),
            ("Chương 12", Chapter, true),
            ("Chương một: Trời đã sáng", Chapter, false),
            ("CHƯƠNG HAI MƯƠI", Chapter, true),
            ("Chu\u{31b}o\u{31b}ng 3", Chapter, true),
            ("Phần thứ nhất", Part, true),
            ("Hồi 5: Gặp lại", Chapter, false),
            ("Quyển II", Volume, true),
            ("Lời mở đầu", Between, true),
            ("Ngoại truyện 1", Between, true),
            ("Vĩ thanh", End, true),
            ("第一章", Chapter, true),
            ("第十二章　风暴", Chapter, false),
            ("第三章风暴", Chapter, false),
            ("第１回 夜明け", Chapter, false),
            ("第二部分", Part, true),
            ("第二卷：长夜", Part, false),
            ("第五話「再会」", Chapter, false),
            ("序章", Between, true),
            ("楔子", Between, true),
            ("番外二", Between, true),
            ("尾声", End, true),
            ("エピローグ", End, true),
        ] {
            assert_eq!(opener(line), Some(Opener { rank, bare }), "{line}");
        }
    }

    #[test]
    fn leaves_prose_alone() {
        for line in [
            "Part of him wanted to leave.",
            "Part one of the plan was simple.",
            "Part one—the easy part—was over.",
            "Part 2's ending was weak.",
            "Part one, he thought, was over.",
            "Chapter 3 was the hardest to write.",
            "Chapter and verse, she knew it all.",
            "Book two flights, he said.",
            "Book me a room.",
            "Act one way and speak another.",
            "Prologue aside, the play was good.",
            "Interlude music played.",
            "Introduction to a stranger",
            "Phần lớn mọi người đã về.",
            "Phần một của kế hoạch đã xong.",
            "Hồi đó tôi còn nhỏ.",
            "Hồi một giờ sáng, trời mưa.",
            "Hồi bà còn trẻ, làng này rất nghèo.",
            "Tập trung vào!",
            "第一部分的内容很简单。",
            "第三回合开始了。",
            "第一节课他就睡着了。",
            "第二天，他走了。",
            "序幕拉开了。",
            "Chapter 1 The Storm\t12",
            "Chapter 1 ........ 12",
            "",
        ] {
            assert_eq!(opener(line), None, "{line}");
        }
    }
}
