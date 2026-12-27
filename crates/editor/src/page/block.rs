//! How tall every part of a text is, and where the letters in it stand. Places are in
//! points, counted from the upper left corner of the part.

use std::ops::Range;
use std::rc::Rc;

use rune::Span;
use rune::text::{Affinity, Alignment, BrokenParagraph, SpanBoxRun, SpanStyle, TextFlow, TextInput, TextSystem};

use super::divide::{Cut, HYPHEN, NARROWER, Ruler, divide};
use super::hand::{Frame, Hand, hand_of};
use super::shown::{Letters, Shown};
use crate::model::{Kind, Node};
use crate::table::{Grid, columns_of, rows_of, widths_of};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn moved(self, x: f32, y: f32) -> Self {
        Self { x: self.x + x, y: self.y + y, ..self }
    }

    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn around(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self { x, y, w: self.right().max(other.right()) - x, h: self.bottom().max(other.bottom()) - y }
    }
}

/// Room that something beside a paragraph takes of its first lines.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Beside {
    pub left: f32,
    pub right: f32,
    /// How far down it reaches.
    pub until: f32,
}

/// Some lines of a paragraph that are all as wide.
#[derive(Clone)]
pub struct Piece {
    /// In what the paragraph shows.
    pub range: Range<usize>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// How far in the first line begins.
    pub indent: f32,
    pub way: Lines,
    /// The lines, if they were chosen here. Rune must not end them elsewhere.
    pub lines: Vec<Range<usize>>,
    pub letters: Rc<Letters>,
    layout: Rc<BrokenParagraph>,
    scale: f32,
}

impl Piece {
    fn flow(&self) -> TextFlow<'_> {
        TextFlow::Single(&self.layout)
    }

    /// Where a caret stands, with the height of its line.
    fn caret(&self, at: usize, side: Affinity) -> Rect {
        let at = at - self.range.start;
        let s = self.scale;
        let caret = self.flow().caret(at, side, 0.0);
        let (top, bottom) = self.flow().line_bounds(at, side);
        Rect::new(self.x + caret.x0 / s, self.y + top / s, 0.0, (bottom - top) / s)
    }

    /// The boxes around a part of it, line by line.
    fn boxes(&self, range: Range<usize>) -> impl Iterator<Item = Rect> {
        let (a, b) = (
            range.start.max(self.range.start) - self.range.start,
            range.end.min(self.range.end).saturating_sub(self.range.start),
        );
        let boxes = if a < b { self.flow().range_boxes(a, b, false) } else { Vec::new() };
        let s = self.scale;
        boxes
            .into_iter()
            .map(move |(b, _)| Rect::new(self.x + b.x0 / s, self.y + b.y0 / s, (b.x1 - b.x0) / s, (b.y1 - b.y0) / s))
    }
}

/// Who chooses the lines of a justified text, and how full they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lines {
    /// Spaces can be wider or a little narrower than usual.
    Even,
    /// Spaces are only made wider. Rune then ends a line where nothing more fits.
    Full,
    /// Rune chooses them.
    #[default]
    Runes,
}

/// How a part of a text is to be set.
#[derive(Clone, Default)]
struct Strip {
    x: f32,
    w: f32,
    indent: f32,
    way: Lines,
    /// Where its lines end, if that was chosen. The last cut can be at its end.
    cuts: Vec<Cut>,
    lines: Vec<Range<usize>>,
    /// The words on its last line, and how much wider their spaces are than usual. That is for
    /// a paragraph that goes on in another strip: Rune takes the line for its last one.
    last: Option<(Range<usize>, f32)>,
}

/// Text that is set.
#[derive(Clone)]
pub struct Words {
    pub shown: Rc<Shown>,
    pub hand: Hand,
    pub pieces: Vec<Piece>,
    pub h: f32,
}

/// A place in what a paragraph shows, and at which end of a line it is where two meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: usize,
    pub side: Affinity,
}

impl Words {
    fn piece(&self, spot: Spot) -> &Piece {
        let ends = |piece: &&Piece| {
            spot.at < piece.range.end || (spot.at == piece.range.end && spot.side == Affinity::Upstream)
        };
        self.pieces.iter().find(ends).unwrap_or(&self.pieces[self.pieces.len() - 1])
    }

    pub fn caret(&self, spot: Spot) -> Rect {
        let piece = self.piece(spot);
        let at = if spot.side == Affinity::Upstream { self.shown.end_of_line(spot.at) } else { spot.at };
        piece.caret(at.max(piece.range.start), spot.side)
    }

    pub fn boxes(&self, range: Range<usize>) -> Vec<Rect> {
        self.pieces.iter().flat_map(|piece| piece.boxes(range.clone())).collect()
    }

    pub fn hit(&self, x: f32, y: f32) -> Spot {
        let last = self.pieces.len() - 1;
        let piece = self
            .pieces
            .iter()
            .enumerate()
            .find(|(i, piece)| *i == last || y < piece.y + piece.h)
            .map_or(&self.pieces[last], |(_, piece)| piece);
        let hit = piece.flow().hit((x - piece.x) * piece.scale, (y - piece.y) * piece.scale);
        Spot { at: piece.range.start + hit.index, side: hit.side }
    }

    /// The beginning or the end of the line that a place is in.
    pub fn line_edge(&self, spot: Spot, end: bool) -> Spot {
        let piece = self.piece(spot);
        let (at, side) =
            piece.flow().line_edge_with_affinity(spot.at.max(piece.range.start) - piece.range.start, spot.side, end);
        let at = piece.range.start + at;
        // The last line of a piece isn't the last one of the text.
        let goes_on = at == piece.range.end && at < self.shown.text.len();
        Spot { at, side: if end && goes_on { Affinity::Upstream } else { side } }
    }
}

/// The parts of a table.
#[derive(Clone)]
pub struct Cells {
    pub cells: Vec<Placed>,
    /// Where columns and rows begin, and where the last ones end.
    pub columns: Vec<f32>,
    pub rows: Vec<f32>,
}

#[derive(Clone)]
pub enum Inside {
    Words(Words),
    /// Blocks below each other.
    Blocks(Vec<Placed>),
    Cells(Cells),
    /// A picture, video or sound, and its caption.
    Figure {
        media: Rect,
        caption: Box<(Rect, Words)>,
    },
    /// The sign between scenes, or a line.
    Break(Option<Words>),
    /// A note that is shown in the text.
    Embed,
}

/// A part in another one.
#[derive(Clone)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    /// Where it begins in the document, counted from where the one around it begins inside.
    pub pos: usize,
    pub block: Rc<Block>,
}

#[derive(Clone)]
pub struct Block {
    /// Stays the same while it is edited, as its name among the elements of the page.
    pub id: u64,
    pub node: Node,
    pub hand: Hand,
    pub w: f32,
    pub h: f32,
    /// How high it is by itself. A cell is as high as its row.
    needs: f32,
    /// What stays free above and below, at least.
    pub above: f32,
    pub below: f32,
    pub inside: Inside,
    context: Context,
}

/// What a part has to know of its surroundings.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Context {
    /// A paragraph comes right before it.
    pub follows: bool,
    /// In an item of a list or a cell of a table, paragraphs aren't told apart.
    pub plain: bool,
    /// The number that its first footnote gets. Nothing if it has none.
    pub first_note: Option<usize>,
    pub beside: Option<Beside>,
}

/// How many footnotes are in a node.
pub fn notes_in(node: &Node) -> usize {
    if node.kind().is_leaf() {
        return usize::from(node.kind() == Kind::Footnote);
    }
    node.content().iter().map(notes_in).sum()
}

/// How high a note is that is shown in a text, on a page this wide.
pub type EmbedHeight<'a> = &'a dyn Fn(&str, f32) -> f32;

/// Sets text for one page.
pub struct Layer<'a> {
    pub text: &'a mut TextSystem,
    pub frame: &'a Frame,
    pub embed: EmbedHeight<'a>,
    /// The name of the last block that got one.
    pub last: &'a mut u64,
}

const NUMBERED: f32 = 1.5;

impl Again {
    fn of(self, old: &[Placed]) -> Option<&Rc<Block>> {
        match self {
            Self::Same(i) | Self::Instead(i) => Some(&old[i].block),
            Self::New => None,
        }
    }
}

impl Layer<'_> {
    /// Sets a node. What was there before is used where it is still the same.
    pub fn block(&mut self, node: &Node, hand: Hand, w: f32, context: Context, old: Option<&Rc<Block>>) -> Rc<Block> {
        if let Some(old) =
            old.filter(|old| old.node.is(node) && old.w == w && old.context == context && old.hand == hand)
        {
            return old.clone();
        }
        let old = old.filter(|old| old.node.kind() == node.kind());
        let id = old.map_or_else(
            || {
                *self.last += 1;
                *self.last
            },
            |old| old.id,
        );
        let own = hand_of(node, hand, self.frame.justify);
        let em = own.size;
        let make = |h: f32, above: f32, below: f32, inside: Inside| {
            Rc::new(Block { id, node: node.clone(), hand, w, h, needs: h, above, below, inside, context })
        };
        let first_note = context.first_note.unwrap_or(1);
        match node.kind() {
            Kind::Paragraph | Kind::Heading | Kind::CodeBlock => {
                let shown = Rc::new(Shown::of(node, first_note));
                match node.kind() {
                    Kind::Paragraph => {
                        let follows = context.follows && !context.plain;
                        let starts = matches!(own.align, Alignment::Start | Alignment::Justify);
                        let indent = if self.frame.indent && follows && starts { 1.55 * em } else { 0.0 };
                        let above = if !self.frame.indent && follows { 0.85 * em } else { 0.0 };
                        let words = self.words(shown, own, w, indent, context.beside);
                        make(words.h, above, 0.0, Inside::Words(words))
                    }
                    Kind::Heading => {
                        let words = self.words(shown, own, w, 0.0, context.beside);
                        make(words.h, 1.9 * em, 0.6 * em, Inside::Words(words))
                    }
                    _ => {
                        let (left, right, until) =
                            context.beside.map_or((0.0, 0.0, 0.0), |b| (b.left, b.right, b.until));
                        let (left, right) = if until > 0.0 { (left, right) } else { (0.0, 0.0) };
                        let mut words = self.words(shown, own, w - left - right - 32.0, 0.0, None);
                        for piece in &mut words.pieces {
                            piece.x += left + 16.0;
                            piece.y += 14.0;
                        }
                        make(words.h + 28.0, 1.1 * em, 1.1 * em, Inside::Words(words))
                    }
                }
            }
            Kind::Blockquote => {
                let (children, h, above, below) = self.children(node, own, w - 4.0 * em, 2.0 * em, context, old);
                make(h, above.max(1.1 * em), below.max(1.1 * em), Inside::Blocks(children))
            }
            Kind::BulletList | Kind::OrderedList | Kind::TaskList => {
                let left = NUMBERED * em;
                let (children, h, above, below) = self.children(node, own, w - left, left, context, old);
                let own = if context.plain { 0.0 } else { 0.8 * em };
                make(h, above.max(own), below.max(own), Inside::Blocks(children))
            }
            Kind::ListItem | Kind::TaskItem | Kind::TableRow | Kind::Doc => {
                let inner = Context { plain: true, follows: false, ..context };
                let (children, h, above, below) = self.children(node, own, w, 0.0, inner, old);
                make(h, above, below, Inside::Blocks(children))
            }
            Kind::TableCell | Kind::TableHeader => {
                let inner = Context { plain: true, follows: false, beside: None, ..context };
                let (mut children, h, above, below) = self.children(node, own, w - 21.0, 10.5, inner, old);
                children.iter_mut().for_each(|child| child.y += 7.5 + above);
                make(h + above + below + 15.0, 0.0, 0.0, Inside::Blocks(children))
            }
            Kind::Table => {
                let (cells, h) = self.table(node, own, w, first_note, old);
                make(h, 1.2 * em, 1.2 * em, Inside::Cells(cells))
            }
            Kind::Figure => {
                let (h, media, caption) = self.figure(node, own, w, first_note);
                let floats = node.attrs().text("float") != "none" && !context.plain;
                let (above, below) =
                    if floats { (0.35 * hand.size, 0.7 * hand.size) } else { (1.5 * hand.size, 1.5 * hand.size) };
                make(h, above, below, Inside::Figure { media, caption: Box::new(caption) })
            }
            Kind::HorizontalRule => match self.frame.scene.clone() {
                Some(sign) => {
                    let shown = Shown::of(
                        &Node::new(Kind::Paragraph, Node::words(if sign.is_empty() { " " } else { &sign })),
                        1,
                    );
                    let words = self.words(Rc::new(shown), Hand { align: Alignment::Center, ..own }, w, 0.0, None);
                    make(words.h, 1.5 * em, 1.5 * em, Inside::Break(Some(words)))
                }
                None => make(1.0, 1.8 * em, 1.8 * em, Inside::Break(None)),
            },
            Kind::NoteEmbed => {
                let h = (self.embed)(node.attrs().text("note"), w);
                make(h, 1.3 * em, 1.3 * em, Inside::Embed)
            }
            Kind::Text | Kind::HardBreak | Kind::Footnote => make(0.0, 0.0, 0.0, Inside::Blocks(Vec::new())),
        }
    }

    /// Puts the blocks in a node below each other. Of the space that two of them want
    /// between them, the larger one is left. What the first and the last want is handed on.
    fn children(
        &mut self,
        node: &Node,
        hand: Hand,
        w: f32,
        x: f32,
        context: Context,
        old: Option<&Rc<Block>>,
    ) -> (Vec<Placed>, f32, f32, f32) {
        let old: &[Placed] = match old.map(|old| &old.inside) {
            Some(Inside::Blocks(old)) => old,
            _ => &[],
        };
        let places = again(old.len(), &|i, node| old[i].block.node.is(node), node.content().iter());
        let mut out: Vec<Placed> = Vec::with_capacity(node.len());
        let (mut y, mut pos, mut above, mut pending) = (0.0, 0, 0.0, 0.0f32);
        let mut note = context.first_note.unwrap_or(1);
        let mut before = None;
        for (i, child) in node.content().iter().enumerate() {
            let notes = notes_in(child);
            let own = Context {
                follows: before == Some(Kind::Paragraph) && child.kind() == Kind::Paragraph,
                plain: context.plain,
                first_note: (notes > 0).then_some(note),
                beside: context.beside.map(|b| Beside { until: b.until - y, ..b }).filter(|b| b.until > 0.0),
            };
            let block = self.block(child, hand, w, own, places[i].of(old));
            if i == 0 {
                above = block.above;
            } else {
                y += pending.max(block.above);
            }
            pending = block.below;
            let h = block.h;
            out.push(Placed { x, y, pos, block });
            y += h;
            pos += child.size();
            note += notes;
            before = Some(child.kind());
        }
        (out, y, above, pending)
    }

    /// Breaks a text into lines.
    pub fn words(&mut self, shown: Rc<Shown>, hand: Hand, w: f32, indent: f32, beside: Option<Beside>) -> Words {
        let w = w.max(hand.size * 2.0);
        let beside = beside.filter(|b| b.until > 0.0);
        // Rune has the last word on where lines end, so there is another way if one doesn't work.
        // What stands beside a picture is narrow, and may need another one than what comes below.
        let (even, full) = (Lines::Even, Lines::Full);
        let ways = [(even, even), (full, even), (full, full), (Lines::Runes, Lines::Runes)];
        let found = ways.into_iter().find_map(|way| self.words_with(&shown, hand, w, indent, beside, way));
        found.unwrap_or_else(|| {
            let strip = Strip { w, indent, ..Strip::default() };
            let piece = self.piece(&shown, 0..shown.text.len(), &hand, &strip, 0.0);
            Words { h: piece.h, shown, hand, pieces: vec![piece] }
        })
    }

    /// Gives nothing if the lines didn't come out as they were chosen.
    fn words_with(
        &mut self,
        shown: &Rc<Shown>,
        hand: Hand,
        w: f32,
        indent: f32,
        beside: Option<Beside>,
        (way, below): (Lines, Lines),
    ) -> Option<Words> {
        let end = shown.text.len();
        let ruler = if hand.align == Alignment::Justify { self.ruler(shown, &hand) } else { None };
        let scale = self.frame.scale;
        let language = self.frame.language.clone();
        let cuts = |range: Range<usize>, w: f32, indent: f32, way: Lines| {
            let ruler = ruler.as_ref().filter(|_| way != Lines::Runes)?;
            let own = Ruler { at: ruler.at[range.start..=range.end].to_vec(), ..*ruler };
            // An element can be a part of a pixel narrower than its text was set for.
            let (narrower, spare) = if way == Lines::Even { (NARROWER, 0.0) } else { (0.0, 1.5) };
            let widths = ((w - indent) * scale - spare, w * scale - spare);
            let cuts = divide(&shown.text[range.clone()], language.as_deref(), &own, widths, narrower)?;
            Some(cuts.into_iter().map(|cut| Cut { at: cut.at + range.start, ..cut }).collect::<Vec<_>>())
        };
        let Some(beside) = beside else {
            let cuts = cuts(0..end, w, indent, way).unwrap_or_default();
            let strip = Strip { x: 0.0, w, indent, way, cuts, ..Strip::default() };
            return self.strips(shown, hand, vec![(0..end, strip)]);
        };
        let narrow = (w - beside.left - beside.right).max(hand.size * 4.0);
        let own = cuts(0..end, narrow, indent, way).unwrap_or_default();
        let mut first = Strip { x: beside.left, w: narrow, indent, way, cuts: own, ..Strip::default() };
        let all = self.strips(shown, hand, vec![(0..end, first.clone())])?;
        let layout = &all.pieces[0].layout;
        // A line that begins beside it stays there completely.
        let first_below = (0..layout.len())
            .find(|i| layout.get(*i).is_some_and(|line| line.metrics().block_min_coord / scale >= beside.until));
        let cut = first_below.and_then(|i| Some((i, layout.get(i)?.text_range().start)));
        let Some((line, cut)) = cut.filter(|(_, cut)| *cut > 0 && *cut < all.shown.text.len()) else {
            return Some(all);
        };
        let last = layout.get(line - 1)?.text_range().start;
        let (cut, last) = (all.shown.at(cut), all.shown.at(last));
        let (cut, last) = (shown.place(cut), shown.place(last));
        first.cuts.retain(|own| own.at <= cut);
        // The line beside it that goes on below is as wide as the others.
        first.last = ruler.as_ref().and_then(|ruler| {
            let words = shown.text[last..cut].trim_end();
            let gaps = words.matches(' ').count();
            let signed = first.cuts.last().is_some_and(|own| own.at == cut && own.sign == HYPHEN);
            let long = ruler.at[last + words.len()] - ruler.at[last] + if signed { ruler.hyphen } else { 0.0 };
            let room = narrow - if line == 1 { indent } else { 0.0 };
            // A little less, so that it still is one line.
            let more = (room - long / scale) / gaps.max(1) as f32 - 0.02;
            (gaps > 0 && more > 0.0).then_some((last..last + words.len(), more))
        });
        let cuts = cuts(cut..end, w, 0.0, below).unwrap_or_default();
        let second = Strip { w, way: below, cuts, ..Strip::default() };
        self.strips(shown, hand, vec![(0..cut, first), (cut..end, second)])
    }

    /// Sets parts of a text below each other that aren't as wide, each with the lines that were
    /// chosen for it. The ranges and cuts are counted in the text without hyphens.
    fn strips(&mut self, whole: &Rc<Shown>, hand: Hand, strips: Vec<(Range<usize>, Strip)>) -> Option<Words> {
        let cuts: Vec<Cut> = strips.iter().flat_map(|(_, strip)| &strip.cuts).copied().collect();
        let is_divided = cuts.iter().any(|cut| !cut.sign.is_empty());
        let shown = if is_divided { Rc::new(whole.divided(&cuts)) } else { whole.clone() };
        // Every place moves by the signs before it.
        let moved = |at: usize| at + cuts.iter().filter(|cut| cut.at <= at).map(|cut| cut.sign.len()).sum::<usize>();
        let (mut pieces, mut y) = (Vec::new(), 0.0);
        for (range, mut strip) in strips {
            let own =
                moved(range.start)..if range.end == whole.text.len() { shown.text.len() } else { moved(range.end) };
            let begins: Vec<usize> = std::iter::once(range.start)
                .chain(strip.cuts.iter().map(|cut| cut.at).filter(|at| *at < range.end))
                .map(|at| moved(at) - own.start)
                .collect();
            if !strip.cuts.is_empty() {
                let ends = begins.iter().skip(1).copied().chain([own.len()]);
                strip.lines = begins.iter().zip(ends).map(|(from, to)| *from..to).collect();
            }
            strip.last =
                strip.last.map(|(range, more)| (moved(range.start) - own.start..moved(range.end) - own.start, more));
            let piece = self.piece(&shown, own, &hand, &strip, y);
            let begin = |i: usize| piece.layout.get(i).map(|line| line.text_range().start);
            let as_chosen =
                piece.layout.len() == begins.len() && begins.iter().enumerate().all(|(i, at)| begin(i) == Some(*at));
            if !strip.lines.is_empty() && !as_chosen {
                return None;
            }
            y += piece.h;
            pieces.push(piece);
        }
        Some(Words { h: y, shown, hand, pieces })
    }

    /// How wide the letters of a text are, if lines can be chosen for it.
    fn ruler(&mut self, shown: &Shown, hand: &Hand) -> Option<Ruler> {
        let text = &shown.text;
        if text.contains(['\n', '\t']) || !text.contains(' ') {
            return None;
        }
        let letters = shown.letters(&(0..text.len()), hand, self.frame.loose);
        let layout = self.lay(text, &letters, hand, &Strip::default(), None);
        let line = layout.get(0).filter(|_| layout.len() == 1)?;
        let (mut at, mut x) = (vec![0.0; text.len() + 1], 0.0);
        for cluster in line.runs().flat_map(|run| run.clusters()) {
            if cluster.is_rtl() {
                return None;
            }
            at[cluster.byte_range()].fill(x);
            x += cluster.advance();
        }
        at[text.len()] = x;
        let width = |layer: &mut Self, text: &str| {
            TextFlow::Single(&layer.lay(text, &Letters::default(), hand, &Strip::default(), None)).width()
        };
        let space = text.find(' ').map(|i| at[i + 1] - at[i])?;
        Some(Ruler { at, space, hyphen: width(self, "-") })
    }

    /// Without a width the text is one long line.
    fn lay(
        &mut self,
        text: &str,
        letters: &Letters,
        hand: &Hand,
        strip: &Strip,
        w: Option<f32>,
    ) -> Rc<BrokenParagraph> {
        let boxes: Vec<SpanBoxRun> = letters
            .boxes
            .iter()
            .map(|(range, style)| SpanBoxRun { start: range.start as u32, end: range.end as u32, style: *style })
            .collect();
        let lines: Vec<(u32, u32)> = strip.lines.iter().map(|line| (line.start as u32, line.end as u32)).collect();
        let align = if w.is_some() { hand.align } else { Alignment::Start };
        let input = TextInput {
            span_styles: &letters.styles,
            span_boxes: &boxes,
            no_wrap_ranges: &lines,
            text_indent: strip.indent,
            wrap_anywhere: true,
            total_fit: align == Alignment::Justify && strip.way != Lines::Full,
            language: self.frame.language.as_deref().and_then(|tag| rune::text::Language::parse(tag).ok()),
            ..TextInput::plain(text, &letters.spans, hand.style())
        };
        let scale = self.frame.scale;
        self.text.layout_for_spec(&input, scale, w.map(|w| w * scale), align)
    }

    fn piece(&mut self, shown: &Shown, range: Range<usize>, hand: &Hand, strip: &Strip, y: f32) -> Piece {
        let mut letters = shown.letters(&range, hand, self.frame.loose);
        let text = &shown.text[range.clone()];
        if let Some((last, more)) = &strip.last {
            let gaps = text[last.clone()].match_indices(' ').map(|(at, _)| at + last.start);
            letters.styles.extend(gaps.map(|at| SpanStyle::new(at, at + 1).letter_spacing(*more)));
        }
        let layout = self.lay(text, &letters, hand, strip, Some(strip.w));
        let scale = self.frame.scale;
        let h = (TextFlow::Single(&layout).height() / scale).max(hand.line());
        let Strip { x, w, indent, way, ref lines, .. } = *strip;
        Piece { range, x, y, w, h, indent, way, lines: lines.clone(), letters: Rc::new(letters), layout, scale }
    }

    fn figure(&mut self, node: &Node, hand: Hand, w: f32, first_note: usize) -> (f32, Rect, (Rect, Words)) {
        let attrs = node.attrs();
        let frame = self.frame;
        let size = if attrs.text("float") == "none" { attrs.text("size") } else { "column" };
        let (x, room) = match size {
            "small" => (0.21 * w, 0.58 * w),
            "wide" => {
                let out = (frame.gutter - 24.0).min(9.0 * frame.hand.size).max(0.0);
                (-out, w + 2.0 * out)
            }
            "full" => (-frame.gutter, w + 2.0 * frame.gutter),
            _ => (0.0, w),
        };
        let own = |name: &str| attrs.number(name).map(|n| n as f32).filter(|n| *n > 0.0);
        let (mw, mh) = match (attrs.text("media"), own("width"), own("height")) {
            ("audio", ..) => (room, 40.0),
            (media, Some(pw), Some(ph)) => {
                let grows = matches!(size, "wide" | "full") || media == "video";
                let by = (room / pw).min(frame.tallest / ph);
                let by = if grows { by } else { by.min(1.0) };
                (pw * by, ph * by)
            }
            _ => (room.min(480.0), (room.min(480.0) * 0.6).min(frame.tallest)),
        };
        let media = Rect::new(x + (room - mw) / 2.0, 0.0, mw, mh);
        let cw = room.min(frame.width);
        let words = self.words(Rc::new(Shown::of(node, first_note)), hand, cw, 0.0, None);
        let caption = Rect::new(x + (room - cw) / 2.0, mh + 0.65 * hand.size, cw, words.h);
        (caption.bottom(), media, (caption, words))
    }

    fn table(&mut self, node: &Node, hand: Hand, w: f32, first_note: usize, old: Option<&Rc<Block>>) -> (Cells, f32) {
        let old: &[Placed] = match old.map(|old| &old.inside) {
            Some(Inside::Cells(old)) => &old.cells,
            _ => &[],
        };
        let all = node.content().iter().flat_map(|row| row.content().iter());
        let places = again(old.len(), &|i, node| old[i].block.node.is(node), all);
        let grid = Grid::of(node);
        let widths = self.columns(node, &grid, hand, w);
        let columns: Vec<f32> = std::iter::once(0.0)
            .chain(widths.iter().scan(0.0, |x, w| {
                *x += w;
                Some(*x)
            }))
            .collect();
        let (mut cells, mut starts) = (Vec::new(), Vec::new());
        let (mut row_start, mut note) = (0, first_note);
        for row in node.content().iter() {
            let mut at = row_start + 1;
            for cell in row.content().iter() {
                let place = grid.find(at);
                let w = columns[place.right.min(grid.width)] - columns[place.left];
                let notes = notes_in(cell);
                let context = Context { first_note: (notes > 0).then_some(note), ..Context::default() };
                note += notes;
                let block = self.block(cell, hand, w, context, places[cells.len()].of(old));
                starts.push((place, block.needs));
                cells.push(Placed { x: columns[place.left], y: 0.0, pos: at, block });
                at += cell.size();
            }
            row_start += row.size();
        }
        let mut heights = vec![0.0f32; grid.height];
        for (place, h) in starts.iter().filter(|(place, _)| place.bottom == place.top + 1) {
            heights[place.top] = heights[place.top].max(*h);
        }
        // What reaches over several rows makes the last of them as high as it takes.
        for (place, h) in starts.iter().filter(|(place, _)| place.bottom > place.top + 1) {
            let others: f32 = heights[place.top..place.bottom - 1].iter().sum();
            heights[place.bottom - 1] = heights[place.bottom - 1].max(h - others);
        }
        let rows: Vec<f32> = std::iter::once(0.0)
            .chain(heights.iter().scan(0.0, |y, h| {
                *y += h;
                Some(*y)
            }))
            .collect();
        for (cell, (place, _)) in cells.iter_mut().zip(&starts) {
            cell.y = rows[place.top];
            let h = rows[place.bottom.min(grid.height)] - rows[place.top];
            if cell.block.h != h {
                Rc::make_mut(&mut cell.block).h = h;
            }
        }
        let h = rows[rows.len() - 1];
        (Cells { cells, columns, rows }, h)
    }

    /// How wide the columns are. Those without a width of their own share the rest by
    /// what is in them.
    fn columns(&mut self, node: &Node, grid: &Grid, hand: Hand, w: f32) -> Vec<f32> {
        let mut own: Vec<Option<f32>> = vec![None; grid.width];
        let mut wants = vec![(25.0f32, 25.0f32); grid.width];
        let mut row_start = 0;
        for row in node.content().iter() {
            let mut at = row_start + 1;
            for cell in row.content().iter() {
                let place = grid.find(at);
                for (i, width) in widths_of(cell).into_iter().flatten().enumerate() {
                    if let Some(width) = width.as_f64().filter(|w| *w > 0.0)
                        && let Some(column) = own.get_mut(place.left + i)
                    {
                        *column = Some(width as f32);
                    }
                }
                if columns_of(cell) == 1 && rows_of(cell) >= 1 {
                    let (least, most) = self.wants(cell, hand);
                    let want = &mut wants[place.left];
                    *want = (want.0.max(least + 21.0), want.1.max(most + 21.0));
                }
                at += cell.size();
            }
            row_start += row.size();
        }
        let fixed: f32 = own.iter().flatten().sum();
        let free: Vec<usize> = (0..grid.width).filter(|i| own[*i].is_none()).collect();
        if free.is_empty() {
            let by = (w / fixed).min(1.0);
            return own.into_iter().map(|w| w.unwrap_or(0.0) * by).collect();
        }
        let least: f32 = free.iter().map(|i| wants[*i].0).sum();
        let most: f32 = free.iter().map(|i| wants[*i].1).sum();
        let by = if fixed + least > w && fixed > 0.0 { ((w - least).max(0.3 * w) / fixed).min(1.0) } else { 1.0 };
        let rest = (w - fixed * by).max(25.0 * free.len() as f32);
        let share = |(a, b): (f32, f32)| {
            if rest >= most {
                b * rest / most
            } else if rest > least {
                a + (rest - least) * (b - a) / (most - least)
            } else {
                a * rest / least
            }
        };
        (0..grid.width).map(|i| own[i].map_or_else(|| share(wants[i]), |w| w * by)).collect()
    }

    /// The least that a cell can be, and what it would like to be.
    fn wants(&mut self, cell: &Node, hand: Hand) -> (f32, f32) {
        let hand = hand_of(cell, hand, false);
        let (mut least, mut most) = (0.0f32, 0.0f32);
        let mut texts = Vec::new();
        cell.descendants(&mut |node, _, _| {
            if node.kind().is_textblock() {
                texts.push(node.clone());
            }
            !node.kind().is_textblock()
        });
        for node in texts {
            let shown = Shown::of(&node, 1);
            let hand = Hand { align: Alignment::Start, ..hand_of(&node, hand, false) };
            let scale = self.frame.scale;
            let letters = shown.letters(&(0..shown.text.len()), &hand, None);
            let mut width = |text: &str, spans: &[Span]| {
                let input = TextInput { span_styles: &[], ..TextInput::plain(text, spans, hand.style()) };
                TextFlow::Single(&self.text.layout_for_spec(&input, scale, None, Alignment::Start)).width() / scale
                    + 1.0
            };
            most = most.max(width(&shown.text, &letters.spans));
            let longest = shown.text.split_whitespace().max_by_key(|word| word.len()).unwrap_or_default();
            least = least.max(width(longest, &[]).min(12.0 * hand.size));
        }
        (least, most.max(least))
    }
}

/// Which of the former blocks is of use for a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Again {
    /// It holds the same.
    Same(usize),
    /// It stood in the same place, and its parts may still be the same.
    Instead(usize),
    New,
}

/// Finds the former blocks for new ones. None of them is used twice, as they have names.
pub fn again<'a>(old: usize, is: &dyn Fn(usize, &Node) -> bool, new: impl Iterator<Item = &'a Node>) -> Vec<Again> {
    let mut used = vec![false; old];
    let (mut next, mut missed) = (0, false);
    let mut all: Vec<Again> = Vec::new();
    for node in new {
        let free = |i: &usize| !used[*i] && is(*i, node);
        let mut found = (next..old.min(next + 4)).find(free);
        if found.is_none() && missed {
            found = (0..old).find(free);
        }
        missed = found.is_none();
        if let Some(found) = found {
            used[found] = true;
            next = found + 1;
        }
        all.push(found.map_or(Again::New, Again::Same));
    }
    let mut next = 0;
    for own in &mut all {
        match own {
            Again::Same(i) => next = *i + 1,
            _ if next < old && !used[next] => {
                *own = Again::Instead(next);
                next += 1;
            }
            _ => {}
        }
    }
    all
}
