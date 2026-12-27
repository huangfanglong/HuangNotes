//! The text of a paragraph as it is shown: letters, and numbers for footnotes.

use std::ops::Range;
use std::rc::Rc;

use huangnotes_base::fonts::{MONO, is_loose};
use huangnotes_base::theme::Theme;
use rune::text::{SpanBox, SpanStyle, TextDecoration};
use rune::{Color, El, Family, Span, rich_shared};

use super::divide::Cut;
use super::hand::Hand;
use super::text::Tone;
use crate::model::{Kind, MarkKind, Marks, Node};

/// Sizes of small letters above and below the line, and how far they are moved.
const SMALL: f32 = 0.833;
const RAISED: f32 = 0.34;
const LOWERED: f32 = -0.2;
const NUMBER: f32 = 0.58;
const CODE: f32 = 0.82;

/// What is shown otherwise than it is in the document: the number of a footnote, which is one
/// place there, and the hyphen of a divided word, which is none.
#[derive(Clone, Debug)]
struct Extra {
    /// Where it is, from the beginning of the paragraph, and how long it is there.
    at: usize,
    size: usize,
    /// Where it is in what is shown.
    shown: Range<usize>,
}

/// What a paragraph shows. Its places are counted in bytes, as in the document, but what is
/// shown can be longer than what is there.
#[derive(Clone, Debug)]
pub struct Shown {
    pub text: Rc<str>,
    runs: Vec<(Range<usize>, Marks)>,
    extras: Vec<Extra>,
    /// The same without divided words.
    whole: Option<Rc<Shown>>,
}

impl Shown {
    pub fn of(node: &Node, first_note: usize) -> Self {
        let (mut text, mut runs, mut extras) = (String::new(), Vec::new(), Vec::new());
        let mut at = 0;
        for child in node.content().iter() {
            let start = text.len();
            match child.kind() {
                Kind::Text => text.push_str(child.text().unwrap_or_default()),
                Kind::HardBreak => text.push('\n'),
                Kind::Footnote => {
                    text.push_str(&(first_note + extras.len()).to_string());
                    extras.push(Extra { at, size: 1, shown: start..text.len() });
                }
                _ => {}
            }
            if !child.marks().is_empty() {
                runs.push((start..text.len(), child.marks().clone()));
            }
            at += child.size();
        }
        Self { text: text.into(), runs, extras, whole: None }
    }

    /// The same with lines that end where it says, and hyphens where that divides a word.
    pub fn divided(self: &Rc<Self>, cuts: &[Cut]) -> Self {
        let mut text = String::with_capacity(self.text.len() + 2 * cuts.len());
        let (mut from, mut signs) = (0, Vec::new());
        for cut in cuts.iter().filter(|cut| !cut.sign.is_empty()) {
            text.push_str(&self.text[from..cut.at]);
            signs.push(Extra { at: self.at(cut.at), size: 0, shown: text.len()..text.len() + cut.sign.len() });
            text.push_str(cut.sign);
            from = cut.at;
        }
        text.push_str(&self.text[from..]);
        // What begins at a cut begins on the next line, and what ends there ends before it.
        let longer = |at: usize, ends: bool| -> usize {
            let before = cuts.iter().filter(|cut| cut.at < at || cut.at == at && !ends);
            before.map(|cut| cut.sign.len()).sum()
        };
        let moved =
            |range: &Range<usize>| range.start + longer(range.start, false)..range.end + longer(range.end, true);
        let mut extras: Vec<Extra> =
            self.extras.iter().map(|extra| Extra { shown: moved(&extra.shown), ..*extra }).chain(signs).collect();
        extras.sort_by_key(|extra| extra.shown.start);
        let runs = self.runs.iter().map(|(range, marks)| (moved(range), marks.clone())).collect();
        Self { text: text.into(), runs, extras, whole: Some(self.clone()) }
    }

    /// What it says, without hyphens at the ends of lines.
    pub fn whole(&self) -> &Self {
        self.whole.as_deref().unwrap_or(self)
    }

    /// Where something is shown that is at `at` in the paragraph. Between the parts of a
    /// divided word that is at the beginning of the second line.
    pub fn place(&self, at: usize) -> usize {
        let before = self.extras.iter().take_while(|extra| extra.at + extra.size <= at);
        let longer: usize = before.map(|extra| extra.shown.len() - extra.size).sum();
        (at + longer).min(self.text.len())
    }

    /// What is shown at a place. In the number of a footnote it is the nearer side.
    pub fn at(&self, place: usize) -> usize {
        let mut longer = 0;
        for extra in &self.extras {
            if place <= extra.shown.start {
                break;
            }
            if place < extra.shown.end {
                return extra.at + extra.size * usize::from(place - extra.shown.start > extra.shown.len() / 2);
            }
            longer += extra.shown.len() - extra.size;
        }
        place - longer
    }

    /// The last place on a line that ends here. Nobody sees the space after a hyphen.
    pub fn end_of_line(&self, place: usize) -> usize {
        let is_divided = self.extras.iter().any(|extra| extra.size == 0 && extra.shown.end == place);
        place - usize::from(is_divided)
    }

    fn numbers(&self) -> impl Iterator<Item = &Extra> {
        self.extras.iter().filter(|extra| extra.size > 0)
    }

    /// The footnote whose number is here.
    pub fn note_at(&self, place: usize) -> Option<usize> {
        self.numbers().find(|number| number.shown.contains(&place)).map(|number| number.at)
    }

    pub fn marks_at(&self, place: usize) -> Option<&Marks> {
        self.runs.iter().find(|(range, _)| range.contains(&place)).map(|(_, marks)| marks)
    }

    /// Small letters that stand above others, such as furigana.
    pub fn readings(&self) -> Vec<(Range<usize>, &str)> {
        let mut out: Vec<(Range<usize>, &str)> = Vec::new();
        for (range, marks) in &self.runs {
            let Some(reading) = marks.find(MarkKind::Ruby).map(|mark| mark.attrs.text("rt")) else { continue };
            match out.last_mut().filter(|(last, before)| last.end == range.start && *before == reading) {
                Some((last, _)) => last.end = range.end,
                None => out.push((range.clone(), reading)),
            }
        }
        out
    }

    /// What decides where the letters of a piece stand.
    pub fn letters(&self, piece: &Range<usize>, hand: &Hand, loose: Option<Family>) -> Letters {
        let mut out = Letters::default();
        for (range, marks) in &self.runs {
            let Some((a, b)) = within(range, piece) else { continue };
            let bold = marks.has(MarkKind::Bold);
            let code = marks.has(MarkKind::Code);
            let small = marks.has(MarkKind::Subscript) || marks.has(MarkKind::Superscript);
            if bold || marks.has(MarkKind::Italic) || code || small {
                let mut span = Span::new(a, b);
                if bold {
                    span = span.weight(if hand.weight > 600.0 { 850.0 } else { 700.0 });
                }
                if marks.has(MarkKind::Italic) {
                    span = span.italic();
                }
                if code || small {
                    span = span.size(hand.size * if code { CODE } else { SMALL });
                }
                out.spans.push(span);
            }
            if code {
                out.styles.push(SpanStyle::new(a, b).family(MONO).expand_line_height(false));
                let pad = 0.34 * CODE * hand.size;
                let (left, right) = (
                    if range.start >= piece.start { pad } else { 0.0 },
                    if range.end <= piece.end { pad } else { 0.0 },
                );
                out.boxes.push((
                    a..b,
                    SpanBox::new().pad_x(left, right).pad_y(0.1 * hand.size, 0.1 * hand.size).radius(4.0),
                ));
            }
            if small {
                let raised = if marks.has(MarkKind::Superscript) { RAISED } else { LOWERED };
                out.styles.push(SpanStyle::new(a, b).baseline_offset(raised * hand.size).expand_line_height(false));
            }
        }
        for number in self.numbers() {
            let Some((a, b)) = within(&number.shown, piece) else { continue };
            out.spans.push(Span::new(a, b).size(hand.size * NUMBER).weight(640.0));
            out.styles.push(SpanStyle::new(a, b).baseline_offset(RAISED * hand.size).expand_line_height(false));
        }
        if let Some(family) = loose {
            let text = &self.text[piece.clone()];
            let mut open: Option<Range<usize>> = None;
            for (at, letter) in text.char_indices().filter(|(_, letter)| is_loose(*letter)) {
                match &mut open {
                    Some(range) if range.end == at => range.end = at + letter.len_utf8(),
                    _ => {
                        out.loose(open.replace(at..at + letter.len_utf8()), family);
                    }
                }
            }
            out.loose(open, family);
        }
        out.spans.sort_by_key(|span| span.start);
        out
    }

    /// An element that shows a piece of it. `more` is laid over it.
    pub fn draw(
        &self,
        piece: &Range<usize>,
        hand: &Hand,
        letters: &Letters,
        t: &Theme,
        more: &[(Range<usize>, More)],
    ) -> El {
        let mut spans = letters.spans.clone();
        let (mut under, mut strikes) = (Vec::new(), Vec::new());
        for (range, marks) in &self.runs {
            let Some((a, b)) = within(range, piece) else { continue };
            for mark in marks.iter() {
                match mark.kind {
                    MarkKind::Highlight => {
                        let colour = mark.attrs.text("color").parse::<usize>().unwrap_or(1).clamp(1, 4);
                        spans.push(Span::new(a, b).bg(t.marks[colour - 1], 0.0));
                    }
                    MarkKind::Comment => {
                        spans.push(Span::new(a, b).bg(t.page.mix(t.accent, 0.12), 0.0));
                        under.push(
                            TextDecoration::underline(a..b)
                                .color(t.page.mix(t.accent, 0.55))
                                .thickness(1.5)
                                .offset(0.26 * hand.size),
                        );
                    }
                    MarkKind::Underline => under.push(TextDecoration::underline(a..b).color(hand.ink.color(t))),
                    MarkKind::Link => {
                        let line = TextDecoration::underline(a..b).color(t.accent);
                        let to_note = mark.attrs.text("href").starts_with("note:");
                        under.push(if to_note { line.dotted().thickness(1.5) } else { line });
                    }
                    MarkKind::Strike => strikes.push((a, b, None)),
                    _ => {}
                }
            }
        }
        for number in self.numbers() {
            if let Some((a, b)) = within(&number.shown, piece) {
                spans.push(Span::new(a, b).color(t.accent));
            }
        }
        for (range, more) in more {
            let Some((a, b)) = within(range, piece) else { continue };
            match more {
                More::Ink(colour) => spans.push(Span::new(a, b).color(*colour)),
                More::Found => spans.push(Span::new(a, b).bg(t.marks[0], 0.0)),
                More::Current => spans.push(Span::new(a, b).bg(t.accent, 0.0).color(t.page)),
                More::Wrong => under.push(TextDecoration::underline(a..b).color(t.bad).wavy()),
                More::Composed => under.push(TextDecoration::underline(a..b).color(hand.ink.color(t))),
                More::Tone(Tone::Quiet, _) => spans.push(Span::new(a, b).color(t.ink_3)),
                More::Tone(Tone::Added, ground) => {
                    under.push(TextDecoration::underline(a..b).color(t.good));
                    spans.extend(ground.then(|| Span::new(a, b).bg(t.good_tint, 0.0)));
                }
                More::Tone(Tone::Removed, ground) => {
                    strikes.push((a, b, Some(t.bad)));
                    spans.extend(ground.then(|| Span::new(a, b).bg(t.bad_tint, 0.0)));
                }
            }
        }
        let text: Rc<str> =
            if *piece == (0..self.text.len()) { self.text.clone() } else { self.text[piece.clone()].into() };
        if hand.struck && !text.is_empty() {
            strikes.push((0, text.len(), None));
        }
        let boxes = letters.boxes.iter().map(|(range, shape)| (range.clone(), shape.bg(t.well)));
        let mut out =
            rich_shared(text, spans.into()).color(hand.ink.color(t)).span_styles(letters.styles.iter().cloned());
        if !letters.boxes.is_empty() {
            out = out.span_boxes(boxes);
        }
        if !under.is_empty() {
            out = out.text_decorations(under);
        }
        if !strikes.is_empty() {
            out = out.strikes(strikes);
        }
        out
    }
}

/// What is laid over letters without moving them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum More {
    Ink(Color),
    /// Found by a search, and the one that it is at.
    Found,
    Current,
    /// Not in the dictionary.
    Wrong,
    /// Still being written by an input method.
    Composed,
    /// Different in another version, and whether the ground behind it is coloured as well.
    Tone(Tone, bool),
}

/// The part of a range that lies in a piece, counted from where the piece begins.
fn within(range: &Range<usize>, piece: &Range<usize>) -> Option<(usize, usize)> {
    let (a, b) = (range.start.max(piece.start), range.end.min(piece.end));
    (a < b).then(|| (a - piece.start, b - piece.start))
}

/// Weights, sizes and typefaces in a piece of a paragraph.
#[derive(Clone, Debug, Default)]
pub struct Letters {
    pub spans: Vec<Span>,
    pub styles: Vec<SpanStyle>,
    pub boxes: Vec<(Range<usize>, SpanBox)>,
}

impl Letters {
    fn loose(&mut self, range: Option<Range<usize>>, family: Family) {
        if let Some(range) = range {
            self.styles.push(SpanStyle::new(range.start, range.end).family(family));
        }
    }
}
