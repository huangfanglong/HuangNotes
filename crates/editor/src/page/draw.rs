//! Draws the parts of a text that are in sight.

use std::ops::Range;

use huangnotes_base::fonts::NORMAL;
use huangnotes_base::theme::Theme;
use rune::text::{Affinity, Alignment};
use rune::tok::TextStyle;
use rune::{Align, El, el, text};

use super::block::{Block, Inside, Lines, Placed, Rect, Spot, Words};
use super::code::Code;
use super::flow::{Flow, Found, Part, inner};
use super::hand::{Frame, Hand, hand_of};
use super::shown::More;
use crate::model::Kind;
use crate::select::Selection;

/// What a page is made of, from the back to the front.
#[derive(Default)]
pub struct Layers {
    /// Grounds of code and headings of tables, and lines.
    pub grounds: Vec<El>,
    /// What is selected or was found.
    pub marks: Vec<El>,
    pub words: Vec<El>,
    pub tops: Vec<El>,
}

pub struct Draw<'a> {
    pub t: &'a Theme,
    pub frame: &'a Frame,
    pub code: &'a Code,
    pub layers: Layers,
    /// Draws a picture or a note that is shown in the text.
    pub place: &'a mut dyn FnMut(&Block, usize, Rect) -> Vec<El>,
    /// Draws the box of a task.
    pub task: &'a dyn Fn(usize, bool, Rect) -> El,
    /// What is laid over the letters, by places in the document.
    pub more: &'a [(Range<usize>, More)],
    pub opacity: f32,
}

fn at(rect: Rect) -> El {
    el().absolute(rect.x, rect.y).size(rect.w, rect.h)
}

impl Draw<'_> {
    fn faded(&self, element: El) -> El {
        if self.opacity < 1.0 { element.opacity(self.opacity) } else { element }
    }

    fn ground(&mut self, element: El) {
        let element = self.faded(element);
        self.layers.grounds.push(element);
    }

    fn put(&mut self, element: El) {
        let element = self.faded(element);
        self.layers.words.push(element);
    }

    pub fn part(&mut self, part: &Part) {
        let block: &Block = part.block;
        match &block.inside {
            Inside::Words(words) => {
                if block.node.kind() == Kind::CodeBlock {
                    let ground =
                        Rect::new(part.x + words.pieces[0].x - 16.0, part.y, words.pieces[0].w + 32.0, block.h);
                    self.ground(at(ground).radius(6.0).fill(self.t.panel));
                }
                self.words(words, part.x, part.y, part.pos + 1, block);
            }
            Inside::Blocks(children) => {
                let own = hand_of(&block.node, block.hand, false);
                for (i, child) in children.iter().enumerate() {
                    if block.node.kind().is_list() {
                        self.sign(block, child, i, part, &own);
                    }
                    self.part(&inner(part, child));
                }
            }
            Inside::Cells(cells) => {
                for cell in &cells.cells {
                    let rect = Rect::new(part.x + cell.x, part.y + cell.y, cell.block.w, cell.block.h);
                    if cell.block.node.kind() == Kind::TableHeader {
                        self.ground(at(rect).fill(self.t.panel));
                    }
                    self.edges(rect);
                    self.part(&inner(part, cell));
                }
            }
            Inside::Figure { media, caption } => {
                for element in (self.place)(block, part.pos, media.moved(part.x, part.y)) {
                    self.put(element);
                }
                let (rect, words) = &**caption;
                self.words(words, part.x + rect.x, part.y + rect.y, part.pos + 1, block);
            }
            Inside::Break(None) => self.ground(at(Rect::new(part.x, part.y, block.w, 1.0)).fill(self.t.line_strong)),
            Inside::Break(Some(words)) => self.words(words, part.x, part.y, part.pos + 1, block),
            Inside::Embed => {
                let rect = Rect::new(part.x, part.y, block.w, block.h);
                for element in (self.place)(block, part.pos, rect) {
                    self.put(element);
                }
            }
        }
    }

    /// The lines around a cell. Neighbours share them.
    fn edges(&mut self, r: Rect) {
        let line = self.t.line;
        let r = Rect::new(r.x - 0.5, r.y - 0.5, r.w + 1.0, r.h + 1.0);
        self.ground(at(r).border(1.0, line));
    }

    /// The dot, number or box before an item of a list.
    fn sign(&mut self, list: &Block, item: &Placed, i: usize, part: &Part, hand: &Hand) {
        let (x, y) = (part.x + item.x, part.y + item.y);
        let em = hand.size;
        if list.node.kind() == Kind::TaskList {
            let size = 0.85 * em;
            let box_at = Rect::new(x - size - 0.55 * em, y + (hand.line() - size) / 2.0, size, size);
            let done = item.block.node.attrs().flag("checked");
            let element = (self.task)(part.pos + 1 + item.pos, done, box_at);
            return self.put(element);
        }
        let sign = if list.node.kind() == Kind::OrderedList {
            let first = list.node.attrs().number("start").unwrap_or(1.0) as usize;
            number(first + i, list.node.attrs().text("type")) + "."
        } else {
            "•".to_owned()
        };
        let style = TextStyle { features: "'tnum' 1", ..hand.style() };
        let w = NUMBERS * em;
        let sign =
            text(sign).font(style).color(hand.ink.color(self.t)).w(w).align(Align::End).absolute(x - w - 0.45 * em, y);
        self.put(sign);
    }

    /// Draws text that is set. The place is that of the block.
    fn words(&mut self, words: &Words, x: f32, y: f32, start: usize, block: &Block) {
        let mut more = match block.node.kind() {
            Kind::CodeBlock => self.code.colours(&words.shown.text, block.node.attrs().text("language"), self.t),
            _ => Vec::new(),
        };
        let end = start + block.node.content().size();
        for (range, own) in self.more.iter().filter(|(range, _)| range.start < end && range.end > start) {
            let place = |pos: usize| words.shown.place(pos.clamp(start, end) - start);
            more.push((place(range.start)..place(range.end), *own));
        }
        let hand = &words.hand;
        for (i, piece) in words.pieces.iter().enumerate() {
            if piece.range.is_empty() {
                continue;
            }
            let mut line = words.shown.draw(&piece.range, hand, &piece.letters, self.t, &more);
            line = line
                .key(format!("{}.{i}", block.id))
                .font(hand.style())
                .w(piece.w)
                .wrap()
                .wrap_anywhere()
                .wrap_greedy()
                .absolute(x + piece.x, y + piece.y);
            line = match hand.align {
                Alignment::Center => line.align(Align::Center),
                Alignment::End | Alignment::Right => line.align(Align::End),
                Alignment::Justify if piece.way == Lines::Full => line.justify(),
                Alignment::Justify => line.justify_total_fit(),
                _ => line,
            };
            if piece.indent != 0.0 {
                line = line.text_indent(piece.indent);
            }
            if !piece.lines.is_empty() {
                line = line.no_wrap_ranges(piece.lines.iter().cloned());
            }
            if let Some(language) = &self.frame.language {
                line = line.lang(language);
            }
            self.put(line);
        }
        for (range, reading) in words.shown.readings() {
            let Some(over) = words.boxes(range).into_iter().next() else { continue };
            let size = hand.size * 0.5;
            let style = TextStyle { line_height: size * 1.2, ..TextStyle::new(size, NORMAL).family(hand.family) };
            // As wide as it needs to be, over the middle of its words.
            let w = over.w.max(reading.chars().count() as f32 * size * 1.1);
            let base = over.y + (over.h - hand.size * 1.25) / 2.0;
            let line = text(reading.to_owned()).font(style).color(hand.ink.color(self.t)).w(w).align(Align::Center);
            self.put(line.absolute(x + over.x + (over.w - w) / 2.0, y + base - size * 0.95));
        }
    }
}

/// How much room the number of an item takes, in sizes.
const NUMBERS: f32 = 3.0;

/// The number of an item in the way that its list counts.
fn number(n: usize, kind: &str) -> String {
    match kind {
        "a" | "A" => {
            let (mut n, mut out) = (n, String::new());
            while n > 0 {
                out.insert(0, (b'a' + ((n - 1) % 26) as u8) as char);
                n = (n - 1) / 26;
            }
            if kind == "A" { out.to_uppercase() } else { out }
        }
        "i" | "I" => {
            const PARTS: [(usize, &str); 13] = [
                (1000, "m"),
                (900, "cm"),
                (500, "d"),
                (400, "cd"),
                (100, "c"),
                (90, "xc"),
                (50, "l"),
                (40, "xl"),
                (10, "x"),
                (9, "ix"),
                (5, "v"),
                (4, "iv"),
                (1, "i"),
            ];
            let (mut n, mut out) = (n, String::new());
            for (value, sign) in PARTS {
                while n >= value {
                    out.push_str(sign);
                    n -= value;
                }
            }
            if kind == "I" { out.to_uppercase() } else { out }
        }
        _ => n.to_string(),
    }
}

/// The places on the page that a range of the document covers, in what is in sight.
pub fn boxes(flow: &Flow, from: usize, to: usize, top: f32, bottom: f32) -> Vec<Rect> {
    let mut out = Vec::new();
    for part in flow.parts(top, bottom) {
        if part.pos < to && part.pos + part.block.node.size() > from {
            boxes_in(&part, from, to, &mut out);
        }
    }
    out
}

fn boxes_in(part: &Part, from: usize, to: usize, out: &mut Vec<Rect>) {
    let start = part.pos + 1;
    let block: &Block = part.block;
    match &block.inside {
        Inside::Words(words) => words_in(&Found { x: part.x, y: part.y, start, words, block }, from, to, out),
        Inside::Figure { caption, .. } => {
            let (rect, words) = &**caption;
            words_in(&Found { x: part.x + rect.x, y: part.y + rect.y, start, words, block }, from, to, out);
        }
        Inside::Blocks(children) | Inside::Cells(super::block::Cells { cells: children, .. }) => {
            for child in children {
                let part = inner(part, child);
                if part.pos < to && part.pos + part.block.node.size() > from {
                    boxes_in(&part, from, to, out);
                }
            }
        }
        Inside::Break(_) | Inside::Embed => {}
    }
}

fn words_in(found: &Found, from: usize, to: usize, out: &mut Vec<Rect>) {
    let end = found.start + found.block.node.content().size();
    if from > end || to < found.start {
        return;
    }
    let shown = &found.words.shown;
    let range: Range<usize> = shown.place(from.saturating_sub(found.start))..shown.place(to.min(end) - found.start);
    out.extend(found.words.boxes(range).into_iter().map(|b| b.moved(found.x, found.y)));
    // The end of the line belongs to it if it goes on in the next one.
    if to > end && from <= end {
        let last = found.words.caret(Spot { at: shown.text.len(), side: Affinity::Upstream });
        out.push(Rect { w: 0.35 * found.words.hand.size, ..last.moved(found.x, found.y) });
    }
}

/// The selected words, as grounds behind them.
pub fn selected(flow: &Flow, selection: &Selection, doc: &crate::model::Node, seen: (f32, f32), t: &Theme) -> Vec<El> {
    let (from, to) = match selection {
        Selection::Text { anchor, head } if anchor != head => ((*anchor).min(*head), (*anchor).max(*head)),
        Selection::All => (0, doc.content().size()),
        _ => return Vec::new(),
    };
    boxes(flow, from, to, seen.0, seen.1).into_iter().map(|b| at(b).fill(t.selection())).collect()
}
