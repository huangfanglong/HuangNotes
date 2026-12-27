//! All blocks of a text below each other, and what is where. Long texts are set little by
//! little: what isn't in sight yet has a height that is guessed.

use std::rc::Rc;

use rune::text::{Affinity, TextSystem};

use super::block::{
    Again, Beside, Block, Context, EmbedHeight, Inside, Layer, Placed, Rect, Spot, Words, again, notes_in,
};
use super::hand::{Frame, hand_of};
use crate::model::{Kind, Mark, MarkKind, Node};

/// Texts up to this many letters are set at once.
const AT_ONCE: usize = 60_000;

struct Slot {
    node: Node,
    pos: usize,
    context: Context,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    above: f32,
    below: f32,
    /// Nothing while its height is only guessed.
    block: Option<Rc<Block>>,
}

/// Where a text block is, on the page and in the document.
pub struct Found<'a> {
    pub x: f32,
    pub y: f32,
    /// Where its text begins in the document.
    pub start: usize,
    pub words: &'a Words,
    pub block: &'a Block,
}

impl Found<'_> {
    pub fn spot(&self, pos: usize, side: Affinity) -> Spot {
        Spot { at: self.words.shown.place(pos.saturating_sub(self.start)), side }
    }

    pub fn pos(&self, spot: Spot) -> usize {
        self.start + self.words.shown.at(spot.at)
    }
}

/// What lies under a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Under {
    Text {
        pos: usize,
        side: Affinity,
    },
    /// A picture, a line, or a note that is shown in the text, by where it begins.
    Node(usize),
}

#[derive(Default)]
pub struct Flow {
    slots: Vec<Slot>,
    frame: Option<Rc<Frame>>,
    doc: Option<Node>,
    text: TextSystem,
    height: f32,
    guessed: usize,
    /// Rises when typefaces arrive that were asked for. Then lines can break elsewhere.
    fonts: u64,
    last: u64,
}

/// A part of the text to draw, with its place.
pub struct Part<'a> {
    pub x: f32,
    pub y: f32,
    /// Where it begins in the document.
    pub pos: usize,
    pub block: &'a Rc<Block>,
}

fn floats(node: &Node) -> bool {
    node.kind() == Kind::Figure && node.attrs().text("float") != "none"
}

/// What begins below everything that text runs around.
fn clears(node: &Node) -> bool {
    match node.kind() {
        Kind::HorizontalRule | Kind::Table | Kind::NoteEmbed | Kind::Figure => true,
        Kind::Heading => node.attrs().number("level").unwrap_or(1.0) < 3.0,
        _ => false,
    }
}

fn letters_in(node: &Node) -> usize {
    node.content().size()
}

impl Flow {
    pub fn frame(&self) -> Option<&Rc<Frame>> {
        self.frame.as_ref()
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    /// Whether some heights are only guessed.
    pub fn is_guessed(&self) -> bool {
        self.guessed > 0
    }

    /// Takes over a document and how it is to be set. What hasn't changed stays as it is.
    pub fn show(&mut self, doc: &Node, frame: &Rc<Frame>, embed: EmbedHeight) {
        for _ in 0..3 {
            self.show_with(doc, frame, embed);
            // Setting a text can bring in a typeface for letters that no other one has.
            if self.fonts == self.turn() {
                break;
            }
        }
    }

    /// Takes up typefaces that have arrived. Gives a number that rises when there are any.
    fn turn(&mut self) -> u64 {
        self.text.sync_external_fonts();
        self.text.follow_chosen();
        self.text.follow_full_faces();
        self.text.follow_async_fallbacks();
        self.text.text_epoch()
    }

    fn show_with(&mut self, doc: &Node, frame: &Rc<Frame>, embed: EmbedHeight) {
        let fonts = self.turn();
        let anew = self.frame.as_ref().is_none_or(|own| **own != **frame) || fonts != self.fonts;
        self.fonts = fonts;
        if !anew && self.doc.as_ref().is_some_and(|own| own.is(doc)) {
            return;
        }
        self.frame = Some(frame.clone());
        self.doc = Some(doc.clone());
        let old = std::mem::take(&mut self.slots);
        let mut old: Vec<Option<Slot>> = old.into_iter().map(Some).collect();
        let is = |i: usize, node: &Node| old[i].as_ref().is_some_and(|slot| slot.node.is(node));
        let places = again(old.len(), &is, doc.content().iter());
        let (mut pos, mut note, mut before) = (0, frame.first_note, None);
        let mut slots = Vec::with_capacity(doc.len());
        for (node, place) in doc.content().iter().zip(places) {
            let (was, parts) = match place {
                Again::Same(i) => (old[i].take(), None),
                Again::Instead(i) => (None, old[i].take().and_then(|slot| slot.block)),
                Again::New => (None, None),
            };
            let notes = notes_in(node);
            let context = Context {
                follows: before == Some(Kind::Paragraph) && node.kind() == Kind::Paragraph,
                plain: false,
                first_note: (notes > 0).then_some(note),
                beside: was.as_ref().and_then(|slot| slot.context.beside),
            };
            let fits = !anew && was.as_ref().is_some_and(|slot| slot.context == context && slot.block.is_some());
            let mut slot = was.filter(|_| !anew).unwrap_or_else(|| guess(node, frame));
            (slot.pos, slot.context) = (pos, context);
            if !fits {
                slot.block = slot.block.take().or(parts).filter(|_| !anew);
                slot.w = if floats(node) { 0.44 * frame.width } else { frame.width };
                slot.h = -1.0;
            }
            slots.push(slot);
            pos += node.size();
            note += notes;
            before = Some(node.kind());
        }
        self.slots = slots;
        let unset = |slot: &&Slot| slot.h < 0.0;
        let letters: usize = self.slots.iter().filter(unset).map(|slot| letters_in(&slot.node)).sum();
        let at_once = letters <= AT_ONCE;
        for i in 0..self.slots.len() {
            if self.slots[i].h < 0.0 {
                if at_once {
                    self.set(i, embed);
                } else {
                    let slot = &mut self.slots[i];
                    let guess = guess(&slot.node, frame);
                    (slot.h, slot.above, slot.below, slot.block) = (guess.h, guess.above, guess.below, None);
                }
            }
        }
        self.stack(embed);
    }

    /// Measures notes again that are shown in the text.
    pub fn forget(&mut self, which: &dyn Fn(&Node) -> bool) {
        fn holds(node: &Node, which: &dyn Fn(&Node) -> bool) -> bool {
            (node.kind() == Kind::NoteEmbed && which(node))
                || (!node.kind().is_textblock() && node.content().iter().any(|child| holds(child, which)))
        }
        for slot in self.slots.iter_mut().filter(|slot| holds(&slot.node, which)) {
            slot.block = None;
        }
        self.doc = None;
    }

    fn set(&mut self, i: usize, embed: EmbedHeight) {
        let Some(frame) = self.frame.clone() else { return };
        let slot = &mut self.slots[i];
        let old = slot.block.take();
        let block = Layer { text: &mut self.text, frame: &frame, embed, last: &mut self.last }.block(
            &slot.node,
            frame.hand,
            slot.w,
            slot.context,
            old.as_ref(),
        );
        (slot.h, slot.above, slot.below) = (block.h, block.above, block.below);
        slot.block = Some(block);
    }

    /// Puts the blocks below each other, and text around pictures that stand beside it.
    fn stack(&mut self, embed: EmbedHeight) {
        let Some(frame) = self.frame.clone() else { return };
        let (em, width) = (frame.hand.size, frame.width);
        let mut beside: Vec<(bool, Rect)> = Vec::new();
        let (mut y, mut pending) = (0.0, 0.0f32);
        self.guessed = 0;
        for i in 0..self.slots.len() {
            let slot = &self.slots[i];
            if floats(&slot.node) {
                let left = slot.node.attrs().text("float") == "left";
                let own = beside.iter().filter(|(side, _)| *side == left).map(|(_, r)| r.bottom()).fold(0.0, f32::max);
                let top = (y + pending + slot.above).max(own);
                if slot.block.is_none() {
                    self.set(i, embed);
                }
                let slot = &mut self.slots[i];
                (slot.x, slot.y) = (if left { 0.0 } else { width - slot.w }, top);
                beside.push((left, Rect::new(slot.x, top, slot.w, slot.h + slot.below)));
                continue;
            }
            let first = i == 0 && slot.node.kind() == Kind::Heading;
            let mut top = y + if first { 0.0 } else { pending.max(slot.above) };
            let bottom = beside.iter().map(|(_, r)| r.bottom()).fold(0.0, f32::max);
            if clears(&slot.node) {
                top = top.max(bottom);
            }
            let room = |left: bool| {
                let own = beside.iter().filter(|(side, r)| *side == left && r.bottom() > top);
                own.fold((0.0f32, 0.0f32), |(w, until), (_, r)| (w.max(r.w + 1.5 * em), until.max(r.bottom() - top)))
            };
            let ((left, a), (right, b)) = (room(true), room(false));
            let around = (a.max(b) > 0.0).then_some(Beside { left, right, until: a.max(b) });
            if slot.context.beside != around {
                self.slots[i].context.beside = around;
                self.set(i, embed);
            }
            let slot = &mut self.slots[i];
            (slot.x, slot.y) = (0.0, top);
            self.guessed += usize::from(slot.block.is_none());
            y = top + slot.h;
            pending = slot.below;
        }
        self.height = beside.iter().map(|(_, r)| r.bottom()).fold(y + pending, f32::max);
    }

    /// Sets what lies between two heights. Says how much what is above has grown by it.
    pub fn set_between(&mut self, top: f32, bottom: f32, embed: EmbedHeight) {
        for _ in 0..8 {
            let guessed: Vec<usize> = self.between(top, bottom).filter(|i| self.slots[*i].block.is_none()).collect();
            if guessed.is_empty() {
                return;
            }
            guessed.into_iter().for_each(|i| self.set(i, embed));
            self.stack(embed);
        }
    }

    /// Sets the block that a place is in, and everything above it, so that the place is
    /// known.
    pub fn set_until(&mut self, pos: usize, embed: EmbedHeight) {
        let last = self.slot_at(pos);
        let mut any = false;
        for i in 0..(last + 1).min(self.slots.len()) {
            if self.slots[i].block.is_none() {
                self.set(i, embed);
                any = true;
            }
        }
        if any {
            self.stack(embed);
        }
    }

    /// Sets some of what is only guessed, from the beginning on. Gives by how much this
    /// moved what lies at `seen`.
    pub fn set_some(&mut self, letters: usize, seen: f32, embed: EmbedHeight) -> f32 {
        let anchor = self.between(seen, seen + 1.0).next();
        let before = anchor.map_or(0.0, |i| self.slots[i].y);
        let mut left = letters;
        for i in 0..self.slots.len() {
            if self.slots[i].block.is_none() {
                left = left.saturating_sub(letters_in(&self.slots[i].node).max(20));
                self.set(i, embed);
                if left == 0 {
                    break;
                }
            }
        }
        self.stack(embed);
        anchor.map_or(0.0, |i| self.slots[i].y) - before
    }

    /// The blocks that lie between two heights.
    fn between(&self, top: f32, bottom: f32) -> impl Iterator<Item = usize> + '_ {
        // Pictures with text around them can reach further down than what comes after.
        let first = self.slots.partition_point(|slot| slot.y + slot.h < top - 2000.0);
        (first..self.slots.len())
            .take_while(move |i| self.slots[*i].y <= bottom || floats(&self.slots[*i].node))
            .filter(move |i| {
                let slot = &self.slots[*i];
                slot.y + slot.h >= top && slot.y <= bottom
            })
    }

    pub fn parts(&self, top: f32, bottom: f32) -> impl Iterator<Item = Part<'_>> {
        self.between(top, bottom).filter_map(|i| {
            let slot = &self.slots[i];
            Some(Part { x: slot.x, y: slot.y, pos: slot.pos, block: slot.block.as_ref()? })
        })
    }

    /// Where a block begins, by its name.
    pub fn place_of(&self, id: u64) -> Option<usize> {
        fn find(part: &Part, id: u64) -> Option<usize> {
            if part.block.id == id {
                return Some(part.pos);
            }
            match &part.block.inside {
                Inside::Blocks(all) | Inside::Cells(super::block::Cells { cells: all, .. }) => {
                    all.iter().find_map(|child| find(&inner(part, child), id))
                }
                _ => None,
            }
        }
        self.parts(f32::MIN, f32::MAX).find_map(|part| find(&part, id))
    }

    pub fn planned(&self, (top, bottom): (f32, f32)) -> Vec<(String, f32)> {
        fn collect(block: &Block, out: &mut Vec<(String, f32)>) {
            match &block.inside {
                Inside::Words(words) => {
                    let drawn = words.pieces.iter().enumerate().filter(|(_, piece)| !piece.range.is_empty());
                    out.extend(drawn.map(|(i, piece)| (format!("{}.{i}", block.id), piece.h)));
                }
                Inside::Blocks(all) | Inside::Cells(super::block::Cells { cells: all, .. }) => {
                    all.iter().for_each(|one| collect(&one.block, out));
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        self.parts(top, bottom).for_each(|part| collect(part.block, &mut out));
        out
    }

    /// The first block of which something is below a height.
    pub fn first_below(&self, y: f32) -> usize {
        self.slots.iter().position(|slot| slot.y + slot.h > y).unwrap_or(self.slots.len())
    }

    /// The how manieth block a place is in.
    pub fn slot_at(&self, pos: usize) -> usize {
        self.slots.partition_point(|slot| slot.pos <= pos).saturating_sub(1)
    }

    fn part_at(&self, pos: usize) -> Option<Part<'_>> {
        let slot = self.slots.get(self.slot_at(pos))?;
        Some(Part { x: slot.x, y: slot.y, pos: slot.pos, block: slot.block.as_ref()? })
    }

    /// The text that a place is in.
    pub fn text_at(&self, pos: usize) -> Option<Found<'_>> {
        let mut part = self.part_at(pos)?;
        loop {
            let start = part.pos + 1;
            let (x, y) = (part.x, part.y);
            let block: &Block = part.block;
            match &block.inside {
                Inside::Words(words) => return Some(Found { x, y, start, words, block }),
                Inside::Figure { caption, .. } => {
                    let (rect, words) = &**caption;
                    return (pos >= start).then_some(Found { x: x + rect.x, y: y + rect.y, start, words, block });
                }
                Inside::Blocks(children) | Inside::Cells(super::block::Cells { cells: children, .. }) => {
                    let i = children.partition_point(|child| start + child.pos <= pos).checked_sub(1)?;
                    part = inner(&part, &children[i]);
                    if part.pos == pos && !part.block.node.kind().is_leaf() && pos > start {
                        // Between two of them. It belongs to the one that begins here.
                        return None;
                    }
                }
                Inside::Break(_) | Inside::Embed => return None,
            }
        }
    }

    pub fn caret(&self, pos: usize, side: Affinity) -> Option<Rect> {
        let found = self.text_at(pos)?;
        Some(found.words.caret(found.spot(pos, side)).moved(found.x, found.y))
    }

    /// Where a node is that begins at a place.
    pub fn node_at(&self, pos: usize) -> Option<(Rect, &Rc<Block>)> {
        let mut part = self.part_at(pos)?;
        while part.pos != pos {
            let start = part.pos + 1;
            let (Inside::Blocks(children) | Inside::Cells(super::block::Cells { cells: children, .. })) =
                &part.block.inside
            else {
                return None;
            };
            let i = children.partition_point(|child| start + child.pos <= pos).checked_sub(1)?;
            part = inner(&part, &children[i]);
        }
        Some((Rect::new(part.x, part.y, part.block.w, part.block.h), part.block))
    }

    /// The place of a picture, without its caption.
    pub fn media_at(&self, pos: usize) -> Option<Rect> {
        let (rect, block) = self.node_at(pos)?;
        match &block.inside {
            Inside::Figure { media, .. } => Some(media.moved(rect.x, rect.y)),
            _ => Some(rect),
        }
    }

    /// The first block that begins below a height. A picture with text beside it can lie lower
    /// than what comes after it, so it says nothing about the others.
    fn below(&self, y: f32) -> usize {
        let (mut from, mut to) = (0, self.slots.len());
        while from < to {
            let middle = usize::midpoint(from, to);
            match (middle..to).find(|at| !floats(&self.slots[*at].node)) {
                Some(at) if self.slots[at].y <= y => from = at + 1,
                _ => to = middle,
            }
        }
        from
    }

    /// What is at a point, or nearest to it.
    pub fn hit(&self, x: f32, y: f32) -> Option<Under> {
        let on = |slot: &&Slot| {
            floats(&slot.node) && slot.block.is_some() && Rect::new(slot.x, slot.y, slot.w, slot.h).has(x, y)
        };
        let beside = self.slots.iter().filter(|slot| slot.y <= y).rev().take(40).find(on);
        let nearest = || {
            let after = self.below(y);
            let own =
                self.slots[..after].iter().rev().find(|slot| !floats(&slot.node)).or_else(|| self.slots.first())?;
            // In the space between two blocks it is the nearer one.
            let next = self.slots[after..].iter().find(|slot| !floats(&slot.node));
            let down = y - (own.y + own.h);
            Some(next.filter(|next| down > 0.0 && next.y - y < down).unwrap_or(own))
        };
        let slot = beside.or_else(nearest)?;
        under(&Part { x: slot.x, y: slot.y, pos: slot.pos, block: slot.block.as_ref()? }, x, y)
    }
}

/// A letter under the pointer.
pub struct Letter<'a> {
    pub found: Found<'a>,
    /// Where it is in what the paragraph shows.
    pub place: usize,
}

impl Letter<'_> {
    pub fn pos(&self) -> usize {
        self.found.start + self.found.words.shown.at(self.place)
    }

    pub fn mark(&self, kind: MarkKind) -> Option<&Mark> {
        self.found.words.shown.marks_at(self.place)?.find(kind)
    }

    /// The footnote of which this is the number.
    pub fn footnote(&self) -> Option<usize> {
        self.found.words.shown.note_at(self.place).map(|at| self.found.start + at)
    }
}

impl Flow {
    /// Visits every paragraph between two heights, also those in lists and tables. A list can
    /// be far longer than what is between them.
    pub fn texts<'a>(&'a self, from: f32, to: f32, visit: &mut dyn FnMut(Found<'a>)) {
        fn walk<'a>(part: &Part<'a>, between: (f32, f32), visit: &mut dyn FnMut(Found<'a>)) {
            let (start, block) = (part.pos + 1, part.block);
            if part.y + block.h < between.0 || part.y > between.1 {
                return;
            }
            match &block.inside {
                Inside::Words(words) => visit(Found { x: part.x, y: part.y, start, words, block }),
                Inside::Figure { caption, .. } => {
                    let (rect, words) = &**caption;
                    visit(Found { x: part.x + rect.x, y: part.y + rect.y, start, words, block });
                }
                Inside::Blocks(all) | Inside::Cells(super::block::Cells { cells: all, .. }) => {
                    all.iter().for_each(|child| walk(&inner(part, child), between, visit));
                }
                Inside::Break(_) | Inside::Embed => {}
            }
        }
        self.parts(from, to).for_each(|part| walk(&part, (from, to), visit));
    }

    /// The letter at a point, if there is one and not only one near it.
    pub fn letter_at(&self, x: f32, y: f32) -> Option<Letter<'_>> {
        let Under::Text { pos, side } = self.hit(x, y)? else { return None };
        let found = self.text_at(pos)?;
        let spot = found.spot(pos, side);
        let text = found.words.shown.text.clone();
        let edge = |at: usize, side: Affinity| found.words.caret(Spot { at, side }).moved(found.x, found.y);
        let covers = |from: usize, to: usize| {
            let (a, b) = (edge(from, Affinity::Downstream), edge(to, Affinity::Upstream));
            (a.y - b.y).abs() < 1.0 && y >= a.y && y < a.bottom() && x >= a.x.min(b.x) && x < a.x.max(b.x)
        };
        let next = text[spot.at..].chars().next().map(|c| (spot.at, spot.at + c.len_utf8()));
        let last = text[..spot.at].chars().next_back().map(|c| (spot.at - c.len_utf8(), spot.at));
        let place = [next, last].into_iter().flatten().find(|(from, to)| covers(*from, *to))?.0;
        Some(Letter { found, place })
    }
}

/// A part of a part, with its own place.
pub fn inner<'a>(part: &Part<'a>, child: &'a Placed) -> Part<'a> {
    Part { x: part.x + child.x, y: part.y + child.y, pos: part.pos + 1 + child.pos, block: &child.block }
}

fn under(part: &Part, x: f32, y: f32) -> Option<Under> {
    let start = part.pos + 1;
    let text = |words: &Words, left: f32, top: f32| {
        let spot = words.hit(x - left, y - top);
        Under::Text { pos: start + words.shown.at(spot.at), side: spot.side }
    };
    match &part.block.inside {
        Inside::Words(words) => Some(text(words, part.x, part.y)),
        Inside::Figure { media, caption } => {
            let (rect, words) = &**caption;
            let below = y >= part.y + media.bottom() + 0.4 * (rect.y - media.bottom());
            Some(if below { text(words, part.x + rect.x, part.y + rect.y) } else { Under::Node(part.pos) })
        }
        Inside::Break(_) | Inside::Embed => Some(Under::Node(part.pos)),
        Inside::Blocks(children) => {
            let after = children.partition_point(|child| part.y + child.y <= y);
            let own = after.saturating_sub(1);
            let mut child = children.get(own)?;
            if let Some(next) = children.get(own + 1) {
                let down = y - (part.y + child.y + child.block.h);
                if down > 0.0 && part.y + next.y - y < down {
                    child = next;
                }
            }
            under(&inner(part, child), x, y)
        }
        Inside::Cells(cells) => {
            let place =
                |edges: &[f32], at: f32| edges.partition_point(|edge| *edge <= at).clamp(1, edges.len() - 1) - 1;
            let (column, row) =
                (cells.columns[place(&cells.columns, x - part.x)], cells.rows[place(&cells.rows, y - part.y)]);
            let covers = |cell: &&Placed| {
                cell.x <= column && column < cell.x + cell.block.w && cell.y <= row && row < cell.y + cell.block.h
            };
            let cell = cells.cells.iter().find(covers).or_else(|| cells.cells.first())?;
            under(&inner(part, cell), x, y)
        }
    }
}

/// About how tall a block is.
fn guess(node: &Node, frame: &Frame) -> Slot {
    let hand = hand_of(node, frame.hand, false);
    let lines = (node.content().size() as f32 * 0.45 * hand.size / frame.width).ceil().max(1.0);
    let (above, below) = match node.kind() {
        Kind::Paragraph => (if frame.indent { 0.0 } else { 0.85 * hand.size }, 0.0),
        Kind::Heading => (1.9 * hand.size, 0.6 * hand.size),
        _ => (hand.size, hand.size),
    };
    let h = match node.kind() {
        Kind::Figure => frame.width * 0.6,
        Kind::NoteEmbed => 300.0,
        Kind::HorizontalRule => hand.line(),
        _ => lines * hand.line(),
    };
    Slot {
        node: node.clone(),
        pos: 0,
        context: Context::default(),
        x: 0.0,
        y: 0.0,
        w: frame.width,
        h,
        above,
        below,
        block: None,
    }
}
