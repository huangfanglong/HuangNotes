//! The order of texts. It is the common order of Unicode, which browsers use for English:
//! signs, digits, letters. Accents and then capitals decide only between texts that are
//! the same otherwise. `scripts/order.mjs` wrote the lists below.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::LazyLock;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

const SIGNS: &str = "\t\n\u{b}\u{c}\r\u{85}\u{2028}\u{2029} _-‐‒–—―⁓〜,、;⁏:!¡?¿‽.。·⁕⁖⁘⁙⁚⁛⁜⁝⁞'‹›\"«»()[]{}⁅⁆〈〉《》「」『』【】〔〕〖〗〘〙〚〛‖§¶⁋@*⁎⁑/\\&⁊#%‰‱†‡•‣‧⁃⁌⁍′‵〃‸※‿⁔⁀⁐⁁⁂`^°©®+±÷×<=>¬|¦~⁒⁄〄〒〓";
const CURRENCIES: &str = "¤¢$£¥₠₡₢₣₤₥₦₩₪₫€₭₮₯₰₱₲₳₴₵₶₷₸₹₺₻₼₽₾₿⃀₧";
const LETTERS: &str = concat!(
    "aæɐɑɒbʙƀɓƃcȼƈɕdȸʣʥʤɖɗƌȡeɇǝəɛɘɚɜɝɞʚɤfʩƒgɡɢǥɠʛɣƣhʜƕɦɧiıɪɨɩjȷɉʝɟʄkƙʞlʪʫʟƚɫɬɭȴɮƛʎmɱnɴɲƞɳȵŋoœɶɔɵɷȣpƥɸqȹʠɋĸrʀɍɹɺɻɼɽɾɿʁsßʂȿʃƪʅʆtʨƾʧŧƫƭʈȶʇuʉɥʮʯɯɰʊvʋʌwʍxyʏɏƴȝzƍƶȥʐʑɀʒƹƺʓþƿƻƨƽƅʔɂʕʡʢʖǀǁǂǃʗʘʬʭ",
    "αβγδεϝͷϛζͱηθιϳκϗλμνξοπϻϟϙρϼςͼͻͽτυφχψωϡͳϸ",
    "аәӕбвгғӻҕӷдԁђԃҙеєжԫҗзԅԑѕӡԇиҋіјкқӄҡҟҝԟԛлӆԯԓԡљԉԕмӎнԩӊңӈԣҥњԋоөпԥҧҁрҏԗсԍҫтԏҭћуүұѹфхӽӿҳһԧѡѿѽѻцҵчԭҷӌҹҽҿџшщъыьҍѣэюяԙѥѧѫѩѭѯѱѳѵҩԝӏ",
);
const ACCENTS: &str = "\u{332}\u{313}\u{314}\u{301}\u{300}\u{306}\u{302}\u{30c}\u{30a}\u{342}\u{308}\u{30b}\u{303}\u{307}\u{338}\u{327}\u{328}\u{304}\u{30d}\u{316}\u{336}\u{335}\u{305}\u{309}\u{30f}\u{310}\u{311}\u{31b}\u{321}\u{322}\u{323}\u{324}\u{325}\u{326}\u{32d}\u{32e}\u{330}\u{331}\u{334}\u{339}\u{345}\u{358}";

/// What counts as another letter or sign with an accent, though Unicode doesn't write it so.
const VARIANTS: [(char, &str); 20] = [
    ('đ', "d\u{335}"),
    ('ð', "d\u{358}"),
    ('ħ', "h\u{335}"),
    ('ł', "l\u{335}"),
    ('ø', "o\u{338}"),
    ('æ', "a\u{358}e"),
    ('œ', "o\u{358}e"),
    ('ß', "s\u{358}s"),
    ('σ', "ς"),
    ('ґ', "г\u{358}"),
    ('‘', "'\u{332}"),
    ('’', "'\u{313}"),
    ('‚', "'\u{314}"),
    ('‛', "'\u{301}"),
    ('“', "\"\u{332}"),
    ('”', "\"\u{313}"),
    ('„', "\"\u{314}"),
    ('‟', "\"\u{301}"),
    ('〝', "\"\u{300}"),
    ('〟', "\"\u{306}"),
];

const OTHER_SIGNS: u32 = 1 << 16;
const KNOWN_CURRENCIES: u32 = 1 << 20;
const DIGITS: u32 = 2 << 20;
const KNOWN_LETTERS: u32 = 3 << 20;
const OTHER_LETTERS: u32 = 4 << 20;
const HAN: u32 = 6 << 20;

/// Between two letters there is room for those that Vietnamese puts there.
const APART: u32 = 4;

static FIRST: LazyLock<HashMap<char, u32>> = LazyLock::new(|| {
    let signs = (1..).zip(SIGNS.chars()).chain((KNOWN_CURRENCIES..).zip(CURRENCIES.chars()));
    let letters = (KNOWN_LETTERS..).step_by(APART as usize).zip(LETTERS.chars());
    signs.chain(letters).map(|(weight, c)| (c, weight)).collect()
});

/// Whose alphabet a list is sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alphabet {
    #[default]
    Common,
    /// With ă, â, đ, ê, ô, ơ and ư as letters of their own, and its tones in their order.
    Vietnamese,
}

impl Alphabet {
    pub fn of_system() -> Self {
        match rune::system_languages().first() {
            Some(tag) if tag.starts_with("vi") => Self::Vietnamese,
            _ => Self::Common,
        }
    }
}

/// What two texts are compared by, the most important first.
#[derive(Default, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    letters: Vec<u32>,
    accents: Vec<u16>,
    capitals: Vec<bool>,
}

/// Marks of the clipboard and of writing direction that nobody sees.
fn is_ignored(c: char) -> bool {
    matches!(c, '\0'..='\u{8}' | '\u{e}'..='\u{1f}' | '\u{7f}'..='\u{84}' | '\u{86}'..='\u{9f}' | '\u{ad}' | '\u{34f}'
        | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}'
        | '\u{feff}' | '\u{e0000}'..='\u{e01ef}')
}

fn first(c: char) -> u32 {
    if let Some(known) = FIRST.get(&c) {
        return *known;
    }
    let code = c as u32;
    match c {
        '0'..='9' => DIGITS + u32::from(c as u8 - b'0'),
        // Both ways of writing Japanese syllables, and small ones like large ones.
        'ァ'..='ヶ' => first(char::from_u32(code - 0x60).unwrap_or(c)),
        'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'っ' | 'ゃ' | 'ゅ' | 'ょ' | 'ゎ' => OTHER_LETTERS + code + 1,
        '\u{4e00}'..='\u{9fff}' => HAN + code,
        '\u{3400}'..='\u{4dbf}' | '\u{20000}'..='\u{3ffff}' => HAN + (1 << 18) + code,
        _ if c.is_alphanumeric() => OTHER_LETTERS + code,
        _ => OTHER_SIGNS + code,
    }
}

fn accent(c: char, alphabet: Alphabet) -> u16 {
    const TONES: [char; 5] = ['\u{300}', '\u{309}', '\u{303}', '\u{301}', '\u{323}'];
    if alphabet == Alphabet::Vietnamese
        && let Some(tone) = TONES.iter().position(|tone| *tone == c)
    {
        return tone as u16 + 1;
    }
    let known = ACCENTS.chars().position(|known| known == c);
    known.map_or_else(|| 1000 + (c as u32 % 0x8000) as u16, |at| at as u16 + 10)
}

/// The letter that a letter becomes with this mark in Vietnamese, as steps from it.
fn vietnamese(letter: char, mark: char) -> Option<u32> {
    Some(match (letter, mark) {
        ('a', '\u{306}') | ('d', '\u{335}') | ('e' | 'o', '\u{302}') | ('u', '\u{31b}') => 1,
        ('a', '\u{302}') | ('o', '\u{31b}') => 2,
        _ => return None,
    })
}

impl Key {
    /// `natural` reads digits as numbers, so that Chapter 10 comes after Chapter 9.
    fn new(text: &str, natural: bool, alphabet: Alphabet) -> Self {
        let mut key = Self::default();
        let mut before = '\0';
        let mut run = String::new();
        for full in text.nfkd().filter(|c| !is_ignored(*c)) {
            if natural && full.is_ascii_digit() {
                run.push(full);
                continue;
            }
            key.number(&std::mem::take(&mut run));
            for low in full.to_lowercase() {
                let whole = VARIANTS.iter().find(|(c, _)| *c == low).map(|(_, parts)| *parts);
                let mut single = [0; 4];
                for c in whole.unwrap_or(low.encode_utf8(&mut single)).chars() {
                    if !is_combining_mark(c) {
                        key.letters.push(first(c));
                        key.accents.push(0);
                        key.capitals.push(low != full);
                        before = c;
                    } else if alphabet == Alphabet::Vietnamese
                        && let Some(steps) = vietnamese(before, c)
                    {
                        // It may stand behind the tone.
                        key.letters.last_mut().into_iter().for_each(|letter| *letter += steps);
                    } else {
                        key.accents.push(accent(c, alphabet));
                    }
                }
            }
        }
        key.number(&run);
        key
    }

    /// A longer number is larger, once it begins with something other than 0.
    fn number(&mut self, digits: &str) {
        if digits.is_empty() {
            return;
        }
        let digits = digits.trim_start_matches('0');
        self.letters.push(DIGITS + 10 + digits.len() as u32);
        self.letters.extend(digits.chars().map(first));
        self.accents.push(0);
        self.capitals.push(false);
    }
}

fn is_plain(text: &str) -> bool {
    text.bytes().all(|b| matches!(b, b' '..=b'~'))
}

/// Ignores capitals but not accents. The alphabet is fixed: the same sheet has to give the
/// same results on every device.
pub fn compare(a: &str, b: &str) -> Ordering {
    let key = |text| {
        let Key { letters, accents, .. } = Key::new(text, false, Alphabet::Common);
        (letters, accents)
    };
    if a == b { Ordering::Equal } else { key(a).cmp(&key(b)) }
}

/// The same text but for its capitals.
pub fn same(a: &str, b: &str) -> bool {
    a == b || if is_plain(a) && is_plain(b) { a.eq_ignore_ascii_case(b) } else { compare(a, b).is_eq() }
}

/// For lists that somebody reads.
pub fn natural(a: &str, b: &str, alphabet: Alphabet) -> Ordering {
    Key::new(a, true, alphabet).cmp(&Key::new(b, true, alphabet))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sorted by Node, `new Intl.Collator(language, { numeric: true })`.
    fn sorted(list: &str, alphabet: Alphabet) {
        let expected: Vec<&str> = list.split(" | ").collect();
        let mut found = expected.clone();
        found.sort_unstable();
        found.sort_by(|a, b| natural(a, b, alphabet));
        assert_eq!(found, expected);
    }

    #[test]
    fn lists_are_in_the_order_people_expect() {
        sorted(
            "_x | -1 | .x | \"x\" | “x” | #1 | → | 🙂 | 1 | 1.5 | 2 | 10 | a | A | á | Á | ă | â | a b | a-b | ab | æ | Æ | An | ẩn | Ẩn | Anh | Ánh | b | Chapter 007 | chapter 9 | Chapter 9 | Chapter 10 | d | đ | Đ | e | é | ê | ế | fi | FI | resume | Resume | résumé | Résumé | ss | SS | ß | zoe | Zoë | я | あ | 黄",
            Alphabet::Common,
        );
        sorted(
            "a | à | ả | ã | á | ạ | An | Anh | Ánh | ă | ằ | ắ | â | ầ | ậ | ẩn | b | d | đ | Đông | e | ê | o | ô | ơ | ợ | p | u | ư | v",
            Alphabet::Vietnamese,
        );
    }

    #[test]
    fn formulas_ignore_capitals_but_not_accents() {
        for (a, b) in
            [("Mai", "mai"), ("ĐÊM", "đêm"), ("e\u{301}", "é"), ("Ａ１", "a1"), ("x\u{200b}", "x"), ("m²", "M2")]
        {
            assert!(same(a, b), "{a} {b}");
        }
        for (a, b) in [("a", "á"), ("d", "đ"), ("ss", "ß"), ("'", "’"), ("a", "a "), ("1", "01"), ("ı", "i")] {
            assert!(!same(a, b), "{a} {b}");
        }
        assert!(compare("10", "9").is_lt() && compare("a", "B").is_lt() && compare("Zoë", "zoe").is_gt());
    }
}
