//! Colours for code. They borrow those of the page and stay close to the ink.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use huangnotes_base::theme::Theme;
use rune::Color;
use rune_highlights::{HighlightSession, Lang};

use super::shown::More;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Quiet,
    Word,
    Text,
    Number,
}

fn tone(name: &str) -> Option<Tone> {
    let first = name.split('.').next().unwrap_or_default();
    Some(match first {
        "comment" => Tone::Quiet,
        "keyword" | "tag" | "function" | "title" | "selector" => Tone::Word,
        "string" | "attribute" | "property" => Tone::Text,
        "number" | "constant" | "boolean" | "symbol" => Tone::Number,
        _ => return None,
    })
}

type Tones = Rc<Vec<(Range<usize>, Tone)>>;

/// The tones of all blocks of code that were shown, by what they hold.
#[derive(Default)]
pub struct Code {
    known: RefCell<HashMap<(Rc<str>, String), Tones>>,
}

fn read(text: &str, language: &str) -> Vec<(Range<usize>, Tone)> {
    let language = if language.is_empty() { Lang::AUTO } else { Lang::from_name(language).unwrap_or(Lang::AUTO) };
    let mut session = HighlightSession::new(language, text);
    session.flush();
    let (mut out, mut tokens, mut start) = (Vec::new(), Vec::new(), 0);
    for (i, line) in text.split('\n').enumerate() {
        tokens.clear();
        let _ = session.line_tokens_into(i, &mut tokens);
        for (range, token) in &tokens {
            if let Some(tone) = tone(token.name()) {
                let end = range.end.min(line.len());
                if range.start < end && line.is_char_boundary(range.start) && line.is_char_boundary(end) {
                    out.push((start + range.start..start + end, tone));
                }
            }
        }
        start += line.len() + 1;
    }
    out
}

impl Code {
    pub fn colours(&self, text: &Rc<str>, language: &str, t: &Theme) -> Vec<(Range<usize>, More)> {
        let mut known = self.known.borrow_mut();
        if known.len() > 200 {
            known.clear();
        }
        let tones =
            known.entry((text.clone(), language.to_owned())).or_insert_with(|| Rc::new(read(text, language))).clone();
        let colour = |tone: Tone| -> Color {
            match tone {
                Tone::Quiet => t.ink_3,
                Tone::Word => t.accent,
                Tone::Text => t.good,
                Tone::Number => t.warn,
            }
        };
        tones.iter().map(|(range, tone)| (range.clone(), More::Ink(colour(*tone)))).collect()
    }
}
