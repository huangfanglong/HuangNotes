//! The manuscript seen from the side: a line for a page, a block for a chapter.

use huangnotes_base::Window;
use huangnotes_base::types::{OutlineRow, Status};
use huangnotes_base::words::{pages, plural};
use rune::{Color, El, Shape, Tx, canvas_with, el, row};

use crate::rowmenu;
use crate::state::outline::outline;
use crate::state::workspace::{Open, Where, open};
use crate::views::read;

#[derive(Clone, Debug, PartialEq)]
pub struct Block<'a> {
    pub row: &'a OutlineRow,
    /// Printed pages, at least one.
    pub pages: u64,
    /// Its part of the strip, of 1.
    pub share: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Divided<'a> {
    pub blocks: Vec<Block<'a>>,
    pub pages: u64,
    /// What is still to be written.
    pub rest: f32,
}

/// Divides the strip among chapters by length. A goal in words leaves room for what is
/// still to be written.
pub fn divide<'a>(rows: impl Iterator<Item = &'a OutlineRow>, goal: u64) -> Divided<'a> {
    let mut blocks: Vec<Block> =
        rows.map(|row| Block { row, pages: pages(row.words.into()).max(1), share: 0.0 }).collect();
    let written: u64 = blocks.iter().map(|block| block.pages).sum();
    let all = written.max(pages(goal)).max(1);
    blocks.iter_mut().for_each(|block| block.share = block.pages as f32 / all as f32);
    Divided { blocks, pages: all, rest: (all - written) as f32 / all as f32 }
}

/// One line for each page while there is room, otherwise for every few.
fn step(width: f32, pages: u64) -> f32 {
    let page = width / pages as f32;
    let every = [1.0, 2.0, 5.0, 10.0, 25.0, 50.0, 100.0].into_iter().find(|n| n * page >= 3.4).unwrap_or(200.0);
    page * every
}

/// Darker as a chapter comes closer to done.
fn done(status: Option<Status>) -> f32 {
    match status {
        None | Some(Status::Idea) => 0.10,
        Some(Status::Draft) => 0.19,
        Some(Status::Revised) => 0.31,
        Some(Status::Final) => 0.46,
    }
}

/// What a press on a chapter does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Open,
    /// In the reading view it is scrolled to instead.
    Scroll(u64),
}

#[derive(Clone, Copy)]
struct Kind {
    tall: bool,
    press: Press,
}

fn tip(block: &Block) -> String {
    let row = block.row;
    let status = row.status.map_or(String::new(), |status| format!(", {}", Status::label(Some(status)).to_lowercase()));
    let title = rowmenu::name(&row.title, false);
    format!("{title}\n{}, {}{status}", plural(row.words, "word"), plural(block.pages, "page"))
}

fn piece(w: &Window, block: &Block, current: bool, kind: Kind, step: f32) -> El {
    let t = &w.theme;
    let row = block.row;
    let ground = if current { t.page.mix(t.accent, 0.85) } else { t.page.mix(t.ink, done(row.status)) };
    let title = rowmenu::name(&row.title, false);
    let id = row.id.clone();
    // Everything of it grows when the pointer comes near, and the piece under it a little
    // more. That is only drawn, so nothing has to move.
    let bar = |height: f32| {
        let bar = el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(height).radius(1.0).fill(ground);
        if kind.tall { bar.child(leaves(t.ink.alpha(0.11), step).w_full().h_full()) } else { bar }
    };
    let (rest, near, over) = if kind.tall { (26.0, 26.0, 34.0) } else { (3.0, 9.0, 12.0) };
    let own = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).hover_group();
    let target = el()
        .key(format!("chapter-{}", row.id))
        .role("button")
        .label(format!("{title}, {}, {}", plural(row.words, "word"), Status::label(row.status)))
        .help(tip(block))
        .focusable(true)
        .press_on_return()
        .grow(block.share.max(0.0001))
        .min_w(2.0)
        .h_full()
        .hover_group_shared("strip-of-book")
        .child(bar(rest))
        .child(bar(near).group_opacity(0.0, 1.0))
        .child(own.child(bar(over).group_opacity(0.0, 1.0)));
    target.on_press(move |w: &mut Window, tx: &mut Tx| match kind.press {
        Press::Open => open(w, &id, Open::at(Where::of(tx.mods()))),
        Press::Scroll(pane) => read::scroll_to(w, pane, &id, tx),
    })
}

/// What is still to be written: a dashed line, or a box that is open where the last
/// chapter ends.
fn outline_of_rest(color: Color, tall: bool) -> El {
    const DASH: f32 = 4.0;
    canvas_with(move |[w, h], _| {
        let mut shape = Shape::new();
        let mut at = 0.0;
        while at < w {
            let long = DASH.min(w - at);
            shape = shape.rect([at, 0.0, long, 1.0], color);
            if tall {
                shape = shape.rect([at, h - 1.0, long, 1.0], color);
            }
            at += 2.0 * DASH;
        }
        let mut at = 0.0;
        while tall && at < h {
            shape = shape.rect([w - 1.0, at, 1.0, DASH.min(h - at)], color);
            at += 2.0 * DASH;
        }
        shape
    })
    .a11y_hidden()
}

fn leaves(color: Color, step: f32) -> El {
    canvas_with(move |[w, h], _| {
        let mut shape = Shape::new();
        let mut x = step;
        while x <= w {
            shape = shape.rect([x - 1.0, 0.0, 1.0, h], color);
            x += step;
        }
        shape
    })
    .a11y_hidden()
}

fn draw(w: &Window, book: &str, current: Option<&str>, goal: u64, width: f32, kind: Kind) -> Option<El> {
    let t = &w.theme;
    let outline = outline(w, book)?;
    let divided = divide(outline.manuscript(), goal);
    if divided.blocks.is_empty() {
        return None;
    }
    let step = step(width, divided.pages);
    let pieces = divided.blocks.iter().map(|block| piece(w, block, current == Some(&block.row.id), kind, step));
    let rest = (divided.rest > 0.0).then(|| {
        let height = if kind.tall { 26.0 } else { 3.0 };
        outline_of_rest(t.line_strong, kind.tall).grow(divided.rest).h(height).self_end()
    });
    let strip = row().key("strip-of-book").role("navigation").label("Chapters of this book").w_full().gap(2.0);
    Some(strip.items_end().h(if kind.tall { 34.0 } else { 13.0 }).children(pieces).children(rest))
}

/// Above the page of a chapter.
pub fn view(w: &Window, book: &str, current: Option<&str>, _: u64, width: f32) -> Option<El> {
    let width = width - 32.0;
    let strip = draw(w, book, current, 0, width, Kind { tall: false, press: Press::Open })?;
    Some(el().key("manuscript").w_full().px(16.0).child(strip))
}

/// Above the reading view.
pub fn for_reading(w: &Window, book: &str, pane: u64, width: f32) -> Option<El> {
    let width = width - 32.0;
    let strip = draw(w, book, None, 0, width, Kind { tall: false, press: Press::Scroll(pane) })?;
    Some(el().key("manuscript").w_full().px(16.0).child(strip))
}

/// On the page of the book it is large enough to show the pages.
pub fn tall(w: &Window, book: &str, goal: u64, width: f32) -> Option<El> {
    draw(w, book, None, goal, width, Kind { tall: true, press: Press::Open })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(words: &[u32]) -> Vec<OutlineRow> {
        words.iter().map(|words| OutlineRow { id: words.to_string(), words: *words, ..OutlineRow::default() }).collect()
    }

    fn shares(divided: &Divided) -> Vec<f32> {
        divided.blocks.iter().map(|block| block.share).collect()
    }

    #[test]
    fn chapters_get_room_by_their_length() {
        let all = rows(&[2500, 7500]);
        let divided = divide(all.iter(), 0);
        assert_eq!((shares(&divided), divided.pages, divided.rest), (vec![0.25, 0.75], 40, 0.0));
        // An empty one shows as a page.
        assert_eq!(shares(&divide(rows(&[0, 250]).iter(), 0)), [0.5, 0.5]);
    }

    #[test]
    fn a_goal_leaves_room_for_what_is_still_to_be_written() {
        let divided_rows = rows(&[5000]);
        let divided = divide(divided_rows.iter(), 20_000);
        assert_eq!((shares(&divided), divided.rest), (vec![0.25], 0.75));
        assert_eq!(divide(rows(&[30_000]).iter(), 20_000).rest, 0.0);
    }

    #[test]
    fn a_line_stands_for_as_many_pages_as_there_is_room_for() {
        assert_eq!(step(900.0, 100), 9.0);
        assert_eq!(step(900.0, 450), 4.0);
        assert_eq!(step(900.0, 9000), 5.0);
    }
}
