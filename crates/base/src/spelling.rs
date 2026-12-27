//! In which texts words are looked up in the dictionaries of the system. Where there is none
//! for a language, nearly every word would be marked, so a text in it is left alone.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::{Once, OnceLock};

use rune::{El, spell};
use whatlang::{Lang, detect, detect_script};

use crate::tasks;

/// Letters that are enough to tell a language by.
const ENOUGH: usize = 400;
/// With so many letters a text can speak for itself. Shorter ones can seem to be in a language
/// that they aren't in, so they are judged together with what stands around them.
const LONG: usize = 60;
/// How many letters a text adds to the judgement of another one, so that several have a say.
const SHARE: usize = 80;
/// The same in a list of words, where each text is short.
const WORD: usize = 24;
/// How many of the texts around a short one are asked at most.
const NEAR: usize = 24;
/// A long text is judged in parts, which end with a sentence once they have so many letters, and
/// at any space once they have so many.
const PART: (usize, usize) = (80, 300);
/// How many judgements are remembered. A page has far fewer.
const KEPT: usize = 20_000;

/// The languages that can be told apart, by what their tags begin with and by the names they
/// have here. Where two are nearly the same, they share one.
const LANGUAGES: &str = "af:afr am:amh ar:ara az:aze be:bel bg:bul bn:ben ca:cat cs:ces cy:cym da:dan \
    de:deu el:ell en:eng eo:epo es:spa et:est fa:pes fi:fin fr:fra gu:guj he:heb hi:hin hr:hrv hu:hun hy:hye \
    id:ind it:ita ja:jpn jv:jav ka:kat km:khm kn:kan ko:kor la:lat lt:lit lv:lav mk:mkd ml:mal mr:mar ms:ind \
    my:mya nb:nob ne:nep nl:nld nn:nob no:nob or:ori pa:pan pl:pol pt:por ro:ron ru:rus si:sin sk:slk sl:slv \
    sn:sna sr:srp sv:swe ta:tam te:tel th:tha tk:tuk tl:tgl tr:tur uk:ukr ur:urd uz:uzb vi:vie yi:yid zh:cmn \
    zu:zul";

/// What decides about the words of a note, besides the texts they are in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spelling {
    /// Somebody wants to see which words are misspelled.
    pub on: bool,
    /// The language of the book it belongs to.
    pub language: Option<String>,
}

impl Spelling {
    /// Has a field mark the misspelled words in its text. `around` is what stands near it, the
    /// nearest first.
    pub fn mark<'a>(&self, field: El, text: &'a str, around: impl IntoIterator<Item = &'a str>) -> El {
        if !self.on {
            return field.spellcheck(false);
        }
        let texts: Vec<&str> = std::iter::once(text).chain(around.into_iter().take(NEAR)).collect();
        let Judged { parts: known, foreign } = judged(&texts, self.language.as_deref()).swap_remove(0);
        let left_out = parts(text).into_iter().filter(|part| !known.contains(part));
        field.spellcheck(!known.is_empty()).spellcheck_skip(left_out.chain(foreign))
    }
}

/// What is looked up of a text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// The parts in a language that there is a dictionary for.
    parts: Vec<Range<usize>>,
    /// Words in them with letters of another language, such as names.
    foreign: Vec<Range<usize>>,
}

impl Judged {
    /// Nothing is.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// Whether a word that isn't in a dictionary counts as misspelled.
    pub fn counts(&self, from: usize, to: usize) -> bool {
        let is_foreign = self.foreign.iter().any(|word| word.start < to && from < word.end);
        self.parts.iter().any(|part| part.contains(&from)) && !is_foreign
    }
}

/// What is looked up of texts that stand one after the other: only what is in a language that
/// there is a dictionary for. `usually` is the language of the book they are in.
pub fn judged(texts: &[impl AsRef<str>], usually: Option<&str>) -> Vec<Judged> {
    let mut out = vec![Judged::default(); texts.len()];
    // Until the system has said what there is, nothing is marked.
    let Some(there) = dictionaries() else { return out };
    let parts = texts.iter().enumerate().flat_map(|(of, text)| {
        let text = text.as_ref();
        parts(text).into_iter().map(move |part| (of, text, part))
    });
    let parts: Vec<_> = parts.collect();
    let read = parts.iter().map(|(of, text, part)| {
        let text = &text[part.clone()];
        Part { of: *of, text, letters: letters(text), readable: there.reads(text) }
    });
    let all: Vec<Part> = read.collect();
    let usually = usually.and_then(lang).is_none_or(|lang| there.has(lang));
    for (at, (of, text, part)) in parts.into_iter().enumerate() {
        if there.all {
            out[of].parts.push(part);
        } else if there.judge(&all, at, usually) {
            let foreign = words(&text[part.clone()]).filter(|(_, word)| there.is_foreign(word));
            out[of].foreign.extend(foreign.map(|(at, word)| part.start + at..part.start + at + word.len()));
            out[of].parts.push(part);
        }
    }
    out
}

/// The lines of a text, and parts of those that are long, so that each can be in a language of
/// its own.
fn parts(text: &str) -> Vec<Range<usize>> {
    let (mut out, mut from, mut length, mut last) = (Vec::new(), 0, 0, ' ');
    for (at, c) in text.char_indices() {
        let ends = matches!(last, '.' | '!' | '?' | '\u{2026}' | '"' | '\u{201d}' | '\u{2019}' | '\u{bb}');
        if c == '\n' || c == ' ' && (length >= PART.1 || length >= PART.0 && ends) {
            out.push(from..at);
            (from, length) = (at + 1, 0);
        } else {
            length += 1;
        }
        last = c;
    }
    out.push(from..text.len());
    out
}

/// A part of one of the texts that are judged together.
struct Part<'a> {
    /// The how manieth text it is from.
    of: usize,
    text: &'a str,
    letters: usize,
    /// It is written with letters of a language that there is a dictionary for.
    readable: bool,
}

/// The dictionaries that the system has.
#[derive(Debug, PartialEq, Eq)]
struct Dictionaries {
    languages: Vec<Lang>,
    /// The system finds the language of a text by itself, or has a dictionary for one that
    /// can't be told here.
    all: bool,
}

/// What a text is made of.
#[derive(Default)]
struct Sifted {
    /// How many words are written with letters of languages that have a dictionary.
    ours: usize,
    /// How many aren't. Names don't count, because they can be in any text.
    foreign: usize,
    /// One of them isn't, even if it is a name.
    has_foreign: bool,
    /// The words that are, and all of them.
    own: String,
    whole: String,
}

impl Sifted {
    /// It has so many foreign words that it can't be in a language with a dictionary.
    fn is_foreign(&self) -> bool {
        self.foreign > 0 && 10 * self.foreign >= 3 * (self.ours + self.foreign)
    }

    fn add(&mut self, other: &Self) {
        self.ours += other.ours;
        self.foreign += other.foreign;
        self.has_foreign |= other.has_foreign;
        self.own += &other.own;
        self.whole += &other.whole;
    }
}

thread_local! {
    static JUDGED: RefCell<HashMap<u64, bool>> = RefCell::default();
    static PRETENDED: Cell<Option<&'static Dictionaries>> = const { Cell::new(None) };
}

impl Dictionaries {
    fn of(tags: &[String]) -> Self {
        let languages: Vec<Lang> = tags.iter().filter_map(|tag| lang(tag)).collect();
        Self { all: languages.len() < tags.len() || tags.is_empty(), languages }
    }

    fn has(&self, lang: Lang) -> bool {
        self.languages.contains(&lang)
    }

    fn reads(&self, text: &str) -> bool {
        text.is_ascii() || detect_script(text).is_none_or(|script| script.langs().iter().any(|lang| self.has(*lang)))
    }

    fn is_foreign(&self, word: &str) -> bool {
        // English does without letters of its own. Vietnamese has some that nobody else uses.
        let strange = |c: char| match c {
            _ if self.languages == [Lang::Eng] => is_letter(c) && !c.is_ascii(),
            '\u{1ea0}'..='\u{1ef9}' | '\u{1a0}' | '\u{1a1}' | '\u{1af}' | '\u{1b0}' => !self.has(Lang::Vie),
            _ => false,
        };
        word.chars().any(strange) || !self.reads(word)
    }

    /// Whether a text is in one of the languages, if that is certain.
    fn knows(&self, text: &str) -> Option<bool> {
        detect(cut(text, ENOUGH)).filter(whatlang::Info::is_reliable).map(|found| self.has(found.lang()))
    }

    fn sift(&self, text: &str) -> Sifted {
        let mut out = Sifted::default();
        for (_, word) in words(text) {
            out.whole.extend([word, " "]);
            if self.is_foreign(word) {
                out.has_foreign = true;
                out.foreign += usize::from(!is_name(word));
            } else {
                out.own.extend([word, " "]);
                out.ours += 1;
            }
        }
        out
    }

    /// Whether what a text is made of is in one of the languages, if that is certain.
    fn tells(&self, text: &Sifted) -> Option<bool> {
        if text.is_foreign() { Some(false) } else { self.knows(&text.own).or_else(|| self.knows(&text.whole)) }
    }

    fn judge(&self, all: &[Part], at: usize, usually: bool) -> bool {
        let part = &all[at];
        if part.letters == 0 || !part.readable {
            return part.letters == 0;
        }
        let (mut near, mut from, mut letters) = (vec![part.text], Vec::new(), part.letters);
        for other in around(all, at).filter(|other| other.readable && other.letters > 0) {
            if letters >= ENOUGH || near.len() > NEAR {
                break;
            }
            // A long text among short ones has one voice like the others.
            if other.of != part.of {
                if from.contains(&other.of) {
                    continue;
                }
                from.push(other.of);
            }
            near.push(cut(other.text, SHARE));
            letters += other.letters.min(SHARE);
        }
        let mut hasher = DefaultHasher::new();
        (&near, usually, std::ptr::from_ref(self) as usize).hash(&mut hasher);
        JUDGED.with_borrow_mut(|judged| {
            if judged.len() >= KEPT {
                judged.clear();
            }
            *judged.entry(hasher.finish()).or_insert_with(|| self.decide(&near, part.letters, usually))
        })
    }

    /// Judges the first of these texts. The others stand around it.
    fn decide(&self, near: &[&str], letters: usize, usually: bool) -> bool {
        let text = self.sift(near[0]);
        if letters >= LONG
            && let Some(is_known) = self.tells(&text)
        {
            return is_known;
        }
        if text.is_foreign() && self.knows(&text.whole) == Some(false) {
            return false;
        }
        let others: Vec<Sifted> = near[1..].iter().map(|other| self.sift(other)).collect();
        // In a list of words in two languages every other one is in this one.
        let clean =
            near[1..].iter().zip(&others).filter(|(_, other)| !other.has_foreign).map(|(other, _)| cut(other, WORD));
        let clean: Vec<&str> = std::iter::once(near[0]).chain(clean).collect();
        if !text.has_foreign && 5 * clean.len() >= 2 * near.len() && self.knows(&clean.join(" ")) == Some(true) {
            return true;
        }
        // Most lines of a text in another language have foreign words, even if many of its words
        // could be in this one.
        if others.len() > 2 && 5 * others.iter().filter(|other| other.foreign > 0).count() >= 2 * others.len() {
            return false;
        }
        let mut sum = Sifted::default();
        [&text].into_iter().chain(&others).for_each(|one| sum.add(one));
        self.tells(&sum).unwrap_or_else(|| {
            // Nothing is certain. Letters of another language are a sign, and then the book tells.
            let other = text.has_foreign
                && self.knows(&text.own) != Some(true)
                && detect(&text.whole).is_some_and(|found| !self.has(found.lang()));
            !other && usually
        })
    }
}

/// What stands around a place in a list, the nearest first.
pub fn around<T>(all: &[T], place: usize) -> impl Iterator<Item = &T> {
    let near = (1..all.len()).flat_map(move |far| [place.checked_sub(far), Some(place + far)]);
    near.flatten().filter_map(|at| all.get(at))
}

/// Also the marks that some programs put behind a letter instead of using one that has them.
fn is_letter(c: char) -> bool {
    c.is_alphabetic() || ('\u{300}'..='\u{36f}').contains(&c)
}

fn letters(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphabetic()).count()
}

/// The words of a text without the signs around them, and where they are.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    text.split(char::is_whitespace).filter_map(move |piece| {
        let start = at;
        at += piece.len() + text[at + piece.len()..].chars().next().map_or(0, char::len_utf8);
        let word = piece.trim_start_matches(|c| !is_letter(c));
        let start = start + piece.len() - word.len();
        let word = word.trim_end_matches(|c| !is_letter(c));
        (!word.is_empty()).then_some((start, word))
    })
}

/// Begins with a capital, and isn't only made of them.
fn is_name(word: &str) -> bool {
    let mut letters = word.chars();
    letters.next().is_some_and(char::is_uppercase) && !letters.next().is_some_and(char::is_uppercase)
}

/// The beginning of a text, up to a space.
fn cut(text: &str, most: usize) -> &str {
    let Some((end, _)) = text.char_indices().nth(most) else { return text };
    &text[..text[..end].rfind(' ').unwrap_or(end)]
}

fn beginning(tag: &str) -> &str {
    tag.split(['-', '_']).next().unwrap_or_default()
}

/// The language of a tag such as `en-US`.
fn lang(tag: &str) -> Option<Lang> {
    let short = beginning(tag).to_ascii_lowercase();
    let name = LANGUAGES.split_whitespace().find_map(|pair| pair.strip_prefix(&short)?.strip_prefix(':'))?;
    Lang::from_code(name)
}

/// The dictionaries that words are looked up in: those the system prefers, and one for every
/// other language it has some for.
fn chosen(mut preferred: Vec<String>, all: Vec<String>) -> Vec<String> {
    for tag in all {
        let is_new = preferred.iter().all(|other| beginning(other) != beginning(&tag));
        // What has more to it than a language and a country is for something else. Windows has
        // one for Latin words in Japanese.
        if is_new && !tag.contains("-x-") {
            preferred.push(tag);
        }
    }
    preferred
}

/// Asks the system, which takes a moment. Nothing until it has answered. Then the window is
/// drawn anew.
fn dictionaries() -> Option<&'static Dictionaries> {
    static ASKED: Once = Once::new();
    static THERE: OnceLock<Dictionaries> = OnceLock::new();
    if let Some(all) = PRETENDED.get() {
        return Some(all);
    }
    ASKED.call_once(|| {
        let redraw = tasks::redraw();
        std::thread::spawn(move || {
            let tags = chosen(spell::languages(), spell::available_languages());
            spell::set_languages(&tags);
            let _ = THERE.set(Dictionaries::of(&tags));
            redraw();
        });
    });
    THERE.get()
}

/// Has this thread believe that the system has these dictionaries. For tests, which must not
/// depend on the computer they run on.
pub fn pretend(tags: &[&str]) {
    let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
    PRETENDED.set(Some(Box::leak(Box::new(Dictionaries::of(&tags)))));
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: &str = "The rain had stopped by the time they reached the harbour, and nobody on the pier \
                           seemed to remember why the boats were still tied up.";
    const VIETNAMESE: &str = "Cơn mưa đã tạnh khi họ đến bến cảng, và không ai trên cầu tàu còn nhớ vì sao những \
                              chiếc thuyền vẫn bị buộc lại.";
    const FRENCH: &str = "La pluie avait cessé quand ils arrivèrent au port, et personne sur le quai ne semblait \
                          se rappeler pourquoi les bateaux étaient encore attachés.";
    const RUSSIAN: &str = "Дождь прекратился к тому времени, когда они добрались до гавани, и никто на пирсе не \
                           помнил, почему лодки всё ещё привязаны.";
    const CHINESE: &str = "他们到达港口时雨已经停了,码头上似乎没有人记得为什么船还系着。";

    const TALK: [&str; 14] = [
        "“You're late,” said Mai.",
        "“The ferry was late.”",
        "He shrugged and took the lamp down.",
        "“Is she here?”",
        "“Upstairs.”",
        "Nobody spoke for a while.",
        "“When?”",
        "“Before the rain.”",
        "Mai put her bag on the bench.",
        "“Good.”",
        "“You're cold.”",
        "A door closed somewhere above them.",
        "“I know her steps.”",
        "She climbed the stairs slowly.",
    ];
    const GIAO_THOAI: [&str; 12] = [
        "“Con về muộn,” bà nói.",
        "“Trên lầu.”",
        "“Ai?”",
        "“Em.”",
        "Không ai nói gì một lúc lâu.",
        "“Ha ha!”",
        "“Anh em ta đi.”",
        "Hai cha con ra xe.",
        "“Rồi sao?”",
        "Hắn mở laptop, vào website của guild rồi gửi một cái email cho boss.",
        "“Con trai!”",
        "Nàng chậm rãi bước lên cầu thang.",
    ];

    /// Which of these texts are looked up.
    fn known(texts: &[&str], usually: Option<&str>) -> Vec<bool> {
        judged(texts, usually).iter().map(|text| !text.is_empty()).collect()
    }

    fn alone(text: &str) -> bool {
        known(&[text], None)[0]
    }

    /// The words of a text that would be marked if no dictionary had them.
    fn counted<'a>(text: &'a str, around: &[&str]) -> Vec<&'a str> {
        let texts: Vec<&str> = [text].into_iter().chain(around.iter().copied()).collect();
        let judged = judged(&texts, None).swap_remove(0);
        words(text).filter(|(at, word)| judged.counts(*at, at + word.len())).map(|(_, word)| word).collect()
    }

    /// A text at every place among others.
    fn among<'a>(all: &[&'a str], text: &'a str) -> impl Iterator<Item = (usize, Vec<&'a str>)> {
        (0..=all.len()).map(move |at| (at, [&all[..at], &[text], &all[at..]].concat()))
    }

    #[test]
    fn only_languages_with_a_dictionary_are_looked_up() {
        pretend(&["en-US"]);
        assert!(alone(ENGLISH) && known(&TALK, None).iter().all(|is_known| *is_known));
        for other in [VIETNAMESE, FRENCH, RUSSIAN, CHINESE] {
            assert!(!alone(other), "{other}");
        }
        assert_eq!(known(&GIAO_THOAI, None), [false; 12]);
        pretend(&["en-US", "fr-FR", "ru-RU"]);
        for known in [ENGLISH, FRENCH, RUSSIAN] {
            assert!(alone(known), "{known}");
        }
        assert!(!alone(VIETNAMESE));
    }

    #[test]
    fn names_and_mistakes_dont_make_it_another_language() {
        pretend(&["en-US"]);
        for text in [
            "Kaelith, Vorrun and Thalindra of House Drakmoor rode for Mezzar with the Ashenguard and old Brannoch.",
            "I recieved teh letter yesterday and I definately think that he has forgoten what we agreed apon.",
            "Phạm Thị Hồng closed the shop early that evening, and walked home along the river with her brother Đức.",
            "Recieved",
            "Thalindra!",
            "“OK.”",
            "Shopping list",
        ] {
            assert!(alone(text), "{text}");
        }
    }

    #[test]
    fn one_line_doesnt_decide_for_those_around_it() {
        pretend(&["en-US"]);
        let lines = [
            "“OK.”",
            "“Go!”",
            "“Cảm ơn bà.”",
            "你好,老朋友。",
            "Hương put the teh cup down.",
            "She lived in Đà Nẵng.",
            VIETNAMESE,
        ];
        for line in lines {
            for (at, page) in among(&TALK, line) {
                let known = known(&page, None);
                assert!((0..page.len()).all(|i| i == at || known[i]), "{line} at {at}: {known:?}");
            }
        }
        for (at, page) in among(&GIAO_THOAI, ENGLISH) {
            let known = known(&page, None);
            assert!(known[at] && known.iter().filter(|is_known| **is_known).count() <= 2, "at {at}: {known:?}");
        }
    }

    #[test]
    fn a_few_words_follow_what_stands_around_them() {
        pretend(&["en-US"]);
        assert!(among(&GIAO_THOAI, "“Come here!”").all(|(at, page)| !known(&page, None)[at]));
        // Others can't tell anything about a text in other letters.
        assert!(among(&TALK, "“Привет!”").all(|(at, page)| !known(&page, None)[at]));
        assert_eq!(
            known(&["to recieve", "收到", "lamp", "灯", "to remeber", "记住"], None),
            [true, false, true, false, true, false]
        );
        // Letters that English doesn't have are enough where nothing else is.
        assert!(!alone("Không") && !alone("Lãnh Chúa") && !alone("Привет"));
        pretend(&["en-US", "fr-FR"]);
        assert!(alone("Être") && !alone("Привет"));
    }

    #[test]
    fn words_with_letters_of_another_language_dont_count() {
        pretend(&["en-US"]);
        assert_eq!(counted("Hương put the teh cup down.", &TALK), ["put", "the", "teh", "cup", "down"]);
        assert_eq!(counted("“Where is Nguyễn?” she askd.", &TALK), ["Where", "is", "she", "askd"]);
        // Some programs put the marks behind the letters.
        assert_eq!(counted("She said nha\u{300} and left.", &TALK), ["She", "said", "and", "left"]);
        assert_eq!(counted("Zoë smield.", &TALK), ["smield"]);
        pretend(&["en-US", "fr-FR"]);
        assert_eq!(counted("Zoë met Nguyễn there.", &TALK), ["Zoë", "met", "there"]);
    }

    #[test]
    fn a_long_text_can_be_in_two_languages() {
        pretend(&["en-US"]);
        let both = [
            format!("{} {VIETNAMESE}", [ENGLISH; 4].join(" ")),
            format!("{} {ENGLISH}", [VIETNAMESE; 4].join(" ")),
            format!("{ENGLISH}\n{VIETNAMESE}"),
        ];
        for text in &both {
            let judged = judged(&[text], None).swap_remove(0);
            let (english, other) = (text.rfind("harbour").unwrap(), text.rfind("thuyền").unwrap());
            assert!(judged.counts(english, english + 7) && !judged.counts(other, other + 4), "{text}");
        }
        let long = parts(&both[0]);
        assert!(long.len() > 3 && long.iter().all(|part| part.len() < 500));
    }

    #[test]
    fn the_language_of_the_book_decides_where_nothing_else_does() {
        pretend(&["en-US"]);
        assert_eq!((known(&["Anh em"], Some("en")), known(&["Anh em"], Some("vi"))), (vec![true], vec![false]));
        // The text itself knows better.
        assert_eq!((known(&[ENGLISH], Some("vi")), known(&[VIETNAMESE], Some("en"))), (vec![true], vec![false]));
    }

    #[test]
    fn everything_is_looked_up_where_languages_cant_be_told() {
        // A Mac names no dictionaries, and Basque isn't among the languages that are known here.
        for tags in [&[][..], &["en-US", "eu-ES"]] {
            pretend(tags);
            assert!(alone(ENGLISH) && alone(VIETNAMESE));
        }
    }

    #[test]
    fn what_stands_around_comes_the_nearest_first() {
        assert_eq!(around(&[0, 1, 2, 3, 4], 1).copied().collect::<Vec<_>>(), [0, 2, 3, 4]);
        assert_eq!(words("  “Đi, con!” –\nOK ").collect::<Vec<_>>(), [(5, "Đi"), (10, "con"), (22, "OK")]);
    }

    #[test]
    fn there_is_one_dictionary_for_each_language() {
        let tags = |all: &[&str]| all.iter().map(|tag| (*tag).to_owned()).collect::<Vec<_>>();
        let there = tags(&["en-CA", "en-US", "fr-CA", "fr-FR", "ja-Latn-JP-x-ext"]);
        assert_eq!(chosen(tags(&["en-US"]), there), tags(&["en-US", "fr-CA"]));
        for pair in LANGUAGES.split_whitespace() {
            assert!(lang(&format!("{}-XX", &pair[..2])).is_some(), "{pair}");
        }
    }
}
