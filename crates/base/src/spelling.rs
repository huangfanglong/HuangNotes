//! In which passages words are looked up in the dictionaries of the system. Where there is none
//! for a language, nearly every word would be marked, so a passage in it is left alone.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Once, OnceLock};

use rune::spell;
use whatlang::{Lang, Script, detect};

use crate::tasks;

/// Letters that are enough to tell a language by.
const ENOUGH: usize = 400;
/// How many of the passages near a short one are asked. A table can have hundreds in view.
const NEAR: usize = 24;
/// How many passages are remembered.
const KEPT: usize = 4000;

/// The languages that can be told apart, by what their tags begin with and by the names they
/// have here. Where two are nearly the same, they share one.
const LANGUAGES: &str = "af:afr am:amh ar:ara az:aze be:bel bg:bul bn:ben ca:cat cs:ces cy:cym da:dan \
    de:deu el:ell en:eng eo:epo es:spa et:est fa:pes fi:fin fr:fra gu:guj he:heb hi:hin hr:hrv hu:hun hy:hye \
    id:ind it:ita ja:jpn jv:jav ka:kat km:khm kn:kan ko:kor la:lat lt:lit lv:lav mk:mkd ml:mal mr:mar ms:ind \
    my:mya nb:nob ne:nep nl:nld nn:nob no:nob or:ori pa:pan pl:pol pt:por ro:ron ru:rus si:sin sk:slk sl:slv \
    sn:sna sr:srp sv:swe ta:tam te:tel th:tha tk:tuk tl:tgl tr:tur uk:ukr ur:urd uz:uzb vi:vie yi:yid zh:cmn \
    zu:zul";

/// What decides about the words of a note, besides the passages they are in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spelling {
    /// Somebody wants to see which words are misspelled.
    pub on: bool,
    /// The language of the book it belongs to.
    pub language: Option<String>,
}

impl Spelling {
    /// Whether the words of a passage are looked up. See [`covers`].
    pub fn covers(&self, passage: &str, around: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
        self.on && covers(passage, around, self.language.as_deref())
    }
}

/// The dictionaries that the system has.
#[derive(Debug, PartialEq, Eq)]
struct Dictionaries {
    languages: Vec<Lang>,
    /// The system finds the language of a text by itself, or has a dictionary for one that
    /// can't be told here.
    all: bool,
}

impl Dictionaries {
    fn of(tags: &[String]) -> Self {
        let languages: Vec<Lang> = tags.iter().filter_map(|tag| lang(tag)).collect();
        Self { all: languages.len() < tags.len() || tags.is_empty(), languages }
    }

    fn has(&self, lang: Lang) -> bool {
        self.languages.contains(&lang)
    }
}

/// What a passage is probably written in.
#[derive(Clone, Copy)]
struct Guess {
    lang: Lang,
    script: Script,
    sure: bool,
}

thread_local! {
    static GUESSES: RefCell<HashMap<u64, Option<Guess>>> = RefCell::default();
    static PRETENDED: Cell<Option<&'static Dictionaries>> = const { Cell::new(None) };
}

/// Whether the words of a passage are looked up: only if there is a dictionary for its language.
/// A few words don't tell that. They follow the nearest passage `around` them that does, and at
/// last the language that the note `usually` has.
pub fn covers(passage: &str, around: impl IntoIterator<Item = impl AsRef<str>>, usually: Option<&str>) -> bool {
    // Until the system has said what there is, nothing is marked.
    let Some(there) = dictionaries() else { return false };
    let Some(own) = guess(passage).filter(|_| !there.all) else { return true };
    if own.sure {
        return there.has(own.lang);
    }
    let mut all = passage.to_owned();
    for more in around.into_iter().take(NEAR) {
        if let Some(found) = guess(more.as_ref()).filter(|found| found.sure) {
            return there.has(found.lang);
        }
        if all.len() < ENOUGH {
            all.push('\n');
            all.push_str(more.as_ref());
        }
    }
    // Many short ones can tell it together.
    if let Some(found) = guess(&all).filter(|found| found.sure) {
        return there.has(found.lang);
    }
    // English has no letters of its own. Where it is the only language, others tell enough.
    let foreign = there.languages == [Lang::Eng]
        && own.lang != Lang::Eng
        && passage.chars().any(|c| c.is_alphabetic() && !c.is_ascii());
    let readable = own.script.langs().iter().any(|lang| there.has(*lang));
    readable && !foreign && usually.and_then(lang).is_none_or(|lang| there.has(lang))
}

/// What stands around a place in a list, the nearest first.
pub fn around<T>(all: &[T], place: usize) -> impl Iterator<Item = &T> {
    let near = (1..all.len()).flat_map(move |far| [place.checked_sub(far), Some(place + far)]);
    near.flatten().filter_map(|at| all.get(at))
}

fn guess(text: &str) -> Option<Guess> {
    let text = text.char_indices().nth(ENOUGH).map_or(text, |(end, _)| &text[..end]);
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    GUESSES.with_borrow_mut(|guesses| {
        if guesses.len() >= KEPT {
            guesses.clear();
        }
        *guesses.entry(hasher.finish()).or_insert_with(|| {
            let found = detect(text)?;
            Some(Guess { lang: found.lang(), script: found.script(), sure: found.is_reliable() })
        })
    })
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

    fn alone(passage: &str) -> bool {
        covers(passage, [""; 0], None)
    }

    #[test]
    fn only_languages_with_a_dictionary_are_looked_up() {
        pretend(&["en-US"]);
        assert!(alone(ENGLISH));
        for other in [VIETNAMESE, FRENCH, RUSSIAN, CHINESE] {
            assert!(!alone(other), "{other}");
        }
        pretend(&["en-US", "fr-FR", "ru-RU"]);
        for known in [ENGLISH, FRENCH, RUSSIAN] {
            assert!(alone(known), "{known}");
        }
        assert!(!alone(VIETNAMESE));
    }

    #[test]
    fn names_and_mistakes_dont_make_it_another_language() {
        pretend(&["en-US"]);
        for passage in [
            "Kaelith, Vorrun and Thalindra of House Drakmoor rode for Mezzar with the Ashenguard and old Brannoch.",
            "I recieved teh letter yesterday and I definately think that he has forgoten what we agreed apon.",
            "Recieved",
            "Thalindra!",
            "Shopping list",
            "",
            "12.50",
        ] {
            assert!(alone(passage), "{passage}");
        }
    }

    #[test]
    fn a_few_words_follow_what_stands_around_them() {
        pretend(&["en-US"]);
        assert!(!covers("Ha ha!", [VIETNAMESE, ENGLISH], None));
        assert!(covers("Ha ha!", [ENGLISH, VIETNAMESE], None));
        assert!(covers("Zoë smield.", [ENGLISH], None));
        assert!(!covers("Anh em", ["Ha ha!", "Được", "Vâng", "Không", "Ta đi", "Ngày mai", "Anh hùng"], None));
        assert_eq!(around(&[0, 1, 2, 3, 4], 1).copied().collect::<Vec<_>>(), [0, 2, 3, 4]);
        // Letters that English doesn't have are enough where nothing else is.
        assert!(!alone("Không") && !alone("Lãnh Chúa") && !alone("Привет"));
        pretend(&["en-US", "fr-FR"]);
        assert!(alone("Être") && !alone("Привет"));
    }

    #[test]
    fn the_language_of_the_book_decides_where_nothing_else_does() {
        pretend(&["en-US"]);
        let book = |language: &str| Spelling { on: true, language: Some(language.into()) };
        assert!(book("en").covers("Anh em", [""; 0]) && !book("vi").covers("Anh em", [""; 0]));
        // The text itself knows better.
        assert!(book("vi").covers(ENGLISH, [""; 0]) && !book("en").covers(VIETNAMESE, [""; 0]));
        assert!(!Spelling { on: false, ..book("en") }.covers(ENGLISH, [""; 0]));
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
    fn there_is_one_dictionary_for_each_language() {
        let tags = |all: &[&str]| all.iter().map(|tag| (*tag).to_owned()).collect::<Vec<_>>();
        let there = tags(&["en-CA", "en-US", "fr-CA", "fr-FR", "ja-Latn-JP-x-ext"]);
        assert_eq!(chosen(tags(&["en-US"]), there), tags(&["en-US", "fr-CA"]));
        for pair in LANGUAGES.split_whitespace() {
            assert!(lang(&format!("{}-XX", &pair[..2])).is_some(), "{pair}");
        }
    }
}
