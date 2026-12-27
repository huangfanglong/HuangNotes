//! What importers do with the blocks they found: scene breaks, lists, titles
//! and chapters.

use std::collections::HashSet;
use std::iter::Peekable;
use std::vec::IntoIter;

use serde_json::{Value, json};

use crate::inline::marks;
use crate::text::{block_text, is_cjk};
use crate::{Imported, ImportedSection, attr, children, kind, node};
use openers::{Opener, Rank, number, opener, take_apart};

pub(crate) mod media;
mod openers;

/// A longer heading is a paragraph that got the style by mistake.
const MAX_HEADING: usize = 300;

/// How deep quotes, tables and lists of an imported document may nest. Stored
/// documents are JSON, and `serde_json` reads no more than 128 levels of it.
pub(crate) const MAX_NESTING: usize = 10;

/// One whole document, as the `parse` functions return it.
pub(crate) fn document(blocks: Vec<Value>) -> Value {
    let mut blocks = tidy(blocks);
    trim(&mut blocks, is_blank);
    finish(blocks, 0)
}

/// Splits blocks into sections at the headings of the two outermost levels.
/// `found` brings what the file says about itself.
pub(crate) fn split(blocks: Vec<Value>, found: Imported) -> Imported {
    let mut blocks = tidy(blocks);
    promote_openers(&mut blocks);
    join_titles(&mut blocks, 0);
    sections(blocks, found, None)
}

/// Splits blocks whose headings down to the level `listed` come from a table
/// of contents.
pub(crate) fn split_at(blocks: Vec<Value>, found: Imported, listed: i64) -> Imported {
    let mut blocks = tidy(blocks);
    join_titles(&mut blocks, listed);
    close_ranks(&mut blocks, listed);
    let deepest = unlisted_chapters(&blocks, listed).unwrap_or(listed);
    sections(blocks, found, Some(deepest))
}

/// Numbers the levels below `listed` without gaps.
fn close_ranks(blocks: &mut [Value], listed: i64) {
    let mut inner = levels(blocks);
    inner.retain(|&level| level > listed);
    for block in blocks {
        if let Some(rank) = level(block).and_then(|level| inner.iter().position(|&l| l == level)) {
            block["attrs"]["level"] = (listed + 1 + rank as i64).into();
        }
    }
}

/// The level of chapters that a table of contents leaves out. Some name only
/// the parts, or nothing but "Start".
fn unlisted_chapters(blocks: &[Value], listed: i64) -> Option<i64> {
    let mut found: Vec<i64> = Vec::new();
    let mut after_title = false;
    for block in blocks.iter().filter(|block| !is_blank(block)) {
        let level = level(block);
        let inner = level.filter(|&level| level > listed && !after_title);
        found.extend(inner.filter(|_| opener(&block_text(block)).is_some_and(|o| o.rank == Rank::Chapter)));
        // A second heading for the same chapter is none of its own.
        after_title = level.is_some_and(|level| level <= listed) && !Title::read(&block_text(block)).holds_chapters();
    }
    found.iter().max().copied().filter(|_| found.len() > 1)
}

/// Settles what every importer leaves open: ornaments become scene breaks,
/// blank lines beside them go, and so do headings without text.
fn tidy(blocks: Vec<Value>) -> Vec<Value> {
    let justified = is_mostly_justified(&blocks);
    let mut out: Vec<Value> = Vec::with_capacity(blocks.len());
    for mut block in blocks {
        if is_ornament(&block) {
            block = scene_break();
        }
        if level(&block).is_some() {
            if children(&block).is_empty() {
                continue;
            }
            if block_text(&block).chars().count() > MAX_HEADING {
                block = node("paragraph", None, children(&block).to_vec());
            }
        }
        if justified && kind(&block) == "paragraph" && attr(&block, "textAlign") == "justify" {
            block = node("paragraph", None, children(&block).to_vec());
        }
        if is_scene_break(&block) {
            while out.last().is_some_and(is_blank) {
                out.pop();
            }
        }
        let after_break = out.last().is_some_and(is_scene_break);
        if !(after_break && (is_blank(&block) || is_scene_break(&block))) {
            out.push(block);
        }
    }
    out
}

/// An alignment that most paragraphs share is the look of the file and not a
/// decision about one of them.
fn is_mostly_justified(blocks: &[Value]) -> bool {
    let (mut justified, mut all) = (0, 0);
    for block in blocks.iter().filter(|b| kind(b) == "paragraph" && !is_blank(b)) {
        all += 1;
        justified += usize::from(attr(block, "textAlign") == "justify");
    }
    justified * 2 > all
}

fn is_ornament(block: &Value) -> bool {
    matches!(kind(block), "paragraph" | "heading")
        && children(block).iter().all(|n| matches!(kind(n), "text" | "hardBreak"))
        && is_ornamental(&block_text(block))
}

/// Whether a line opens a chapter or a part.
pub(crate) fn is_opener(line: &str) -> bool {
    opener(line).is_some()
}

/// Whether a line holds only ornament, as writers put between scenes.
pub(crate) fn is_ornamental(line: &str) -> bool {
    const ORNAMENTS: &str = "*＊∗⁎✱✲✳✴✶✻✽#＃~～〜∼-‐‑–—―─━_=+•●○◦◎∙⋅·■□▪▫◆◇❖♦♢◊★☆✦✧⁂※❦❧☙❀✿❄§¤";
    let text = line.trim();
    if text.is_empty() || !text.chars().all(|c| c.is_whitespace() || ORNAMENTS.contains(c)) {
        return false;
    }
    let only = |set: &str| text.chars().all(|c| c.is_whitespace() || set.contains(c));
    // "-_-" is a face and "······" a silence.
    let face = text.contains('_') && !only("_");
    let silence = only("·∙⋅") && !text.contains(' ') && text.chars().count() > 1;
    !face && !silence
}

pub(crate) fn scene_break() -> Value {
    node("horizontalRule", None, Vec::new())
}

pub(crate) fn is_scene_break(block: &Value) -> bool {
    kind(block) == "horizontalRule"
}

pub(crate) fn is_blank(block: &Value) -> bool {
    kind(block) == "paragraph" && children(block).is_empty()
}

/// Importers number headings as their file does. Level 0 is the title of the
/// book.
pub(crate) fn heading(level: i64, content: Vec<Value>) -> Value {
    node("heading", Some(json!({ "level": level })), content)
}

pub(crate) fn level(block: &Value) -> Option<i64> {
    if kind(block) == "heading" { attr(block, "level").as_i64() } else { None }
}

fn trim(blocks: &mut Vec<Value>, unwanted: impl Fn(&Value) -> bool) {
    while blocks.last().is_some_and(&unwanted) {
        blocks.pop();
    }
    let start = blocks.iter().take_while(|block| unwanted(block)).count();
    blocks.drain(..start);
}

struct Part {
    heading: Option<Value>,
    level: u8,
    body: Vec<Value>,
}

fn sections(mut blocks: Vec<Value>, mut found: Imported, deepest: Option<i64>) -> Imported {
    join_book_title(&mut blocks);
    let clean = |text: Option<String>| text.map(|t| one_line(&t)).filter(|t| !t.is_empty());
    (found.title, found.author) = (clean(found.title), clean(found.author));
    if let Some(title) = take_title(&mut blocks, found.title.as_deref()) {
        (found.title, found.titled) = (Some(title), true);
    }
    let mut levels = levels(&blocks);
    match deepest {
        Some(deepest) => levels.retain(|&level| level <= deepest),
        None => levels.truncate(section_depth(&blocks, &levels)),
    }
    let deepest = levels.last().copied().unwrap_or(0);
    for part in parts(blocks, &levels) {
        let mut body = part.body;
        if let Some(heading) = &part.heading {
            carry_over(heading, &mut body, 0);
        }
        trim(&mut body, |block| is_blank(block) || is_scene_break(block));
        if part.heading.is_some() || !body.is_empty() {
            let title = part.heading.map(|heading| one_line(&block_text(&heading)));
            found.sections.push(ImportedSection {
                title: title.unwrap_or_default(),
                level: part.level,
                doc: finish(body, deepest),
            });
        }
    }
    if found.sections.is_empty() {
        let doc = crate::empty();
        found.sections.push(ImportedSection { title: String::new(), level: 1, doc });
    }
    found
}

fn parts(blocks: Vec<Value>, levels: &[i64]) -> Vec<Part> {
    let first = |wanted: i64| blocks.iter().position(|block| level(block) == Some(wanted));
    // Parts before the first outermost heading have nothing to be inside of.
    let outermost = levels.first().and_then(|&level| first(level));
    let lift = levels.iter().position(|&level| first(level) < outermost).unwrap_or(0);
    let mut parts = vec![Part { heading: None, level: 1, body: Vec::new() }];
    for (at, block) in blocks.into_iter().enumerate() {
        let index = level(&block).and_then(|level| levels.iter().position(|&l| l == level));
        if let Some(index) = index {
            let lift = if Some(at) < outermost { lift } else { 0 };
            let level = index.saturating_sub(lift) as u8 + 1;
            parts.push(Part { heading: Some(block), level, body: Vec::new() });
        } else if let Some(part) = parts.last_mut() {
            part.body.push(block);
        }
    }
    parts
}

/// Brings heading levels into the range of the format. Headings inside a
/// section count from the level below the headings that start one.
fn finish(mut blocks: Vec<Value>, above: i64) -> Value {
    if blocks.is_empty() {
        return crate::empty();
    }
    relevel(&mut blocks, above);
    node("doc", None, blocks)
}

fn relevel(blocks: &mut [Value], above: i64) {
    for block in blocks {
        if let Some(level) = level(block) {
            block["attrs"]["level"] = (level - above).clamp(1, 4).into();
        } else if let Some(content) = block.get_mut("content").and_then(Value::as_array_mut) {
            relevel(content, above);
        }
    }
}

/// A title is plain text, so footnotes and comments on a heading move to the
/// first paragraph after it.
fn carry_over(heading: &Value, blocks: &mut Vec<Value>, from: usize) {
    let content = children(heading);
    let notes: Vec<Value> = content.iter().filter(|n| kind(n) == "footnote").cloned().collect();
    let comment = content.iter().flat_map(marks).find(|mark| kind(mark) == "comment");
    if notes.is_empty() && comment.is_none() {
        return;
    }
    let after = blocks[from..].iter().position(|b| kind(b) == "paragraph" && !is_blank(b));
    let at = after.map_or(from, |after| from + after);
    if after.is_none() {
        blocks.insert(from, node("paragraph", None, Vec::new()));
    }
    let mut content = children(&blocks[at]).to_vec();
    if let Some(comment) = comment {
        comment_on_first_word(&mut content, comment);
    }
    content.splice(0..0, notes);
    blocks[at]["content"] = content.into();
}

fn comment_on_first_word(content: &mut Vec<Value>, comment: &Value) {
    let Some(at) = content.iter().position(|node| kind(node) == "text") else { return };
    if marks(&content[at]).iter().any(|mark| kind(mark) == "comment") {
        return;
    }
    let text = content[at]["text"].as_str().unwrap_or("");
    let mut seen = false;
    let end = text
        .find(|c: char| {
            let stop = seen && (c.is_whitespace() || is_cjk(c));
            seen |= !c.is_whitespace();
            stop
        })
        .unwrap_or(text.len());
    let (word, rest) = (text[..end].to_owned(), text[end..].to_owned());
    let mut first = content[at].clone();
    first["text"] = word.into();
    first["marks"] = marks(&first).iter().chain([comment]).cloned().collect();
    if rest.is_empty() {
        content[at] = first;
    } else {
        content[at]["text"] = rest.into();
        content.insert(at, first);
    }
}

/// Levels of the headings in the text, the outermost first.
fn levels(blocks: &[Value]) -> Vec<i64> {
    let mut levels: Vec<i64> = blocks.iter().filter_map(level).collect();
    levels.sort_unstable();
    levels.dedup();
    levels
}

/// Two levels start sections, or more where chapters lie deeper: a volume can
/// hold parts that hold chapters.
fn section_depth(blocks: &[Value], levels: &[i64]) -> usize {
    let deepest = blocks
        .iter()
        .filter_map(|block| Some((level(block)?, opener(&block_text(block))?)))
        .filter(|(_, opener)| opener.rank == Rank::Chapter)
        .filter_map(|(level, _)| levels.iter().position(|&l| l == level))
        .max();
    deepest.map_or(2, |index| (index + 1).max(2))
}

/// The title of a book can take up several paragraphs.
fn join_book_title(blocks: &mut Vec<Value>) {
    let mut at = 0;
    while at < blocks.len() {
        let next = at + 1 + blocks[at + 1..].iter().take_while(|block| is_blank(block)).count();
        if level(&blocks[at]) == Some(0) && blocks.get(next).and_then(level) == Some(0) {
            let gap = json!({ "type": "hardBreak" });
            let lines = children(&blocks[at]).iter().chain([&gap]).chain(children(&blocks[next]));
            blocks[at]["content"] = lines.cloned().collect();
            blocks.drain(at + 1..=next);
        } else {
            at += 1;
        }
    }
}

/// Takes out the heading that is the title of the whole book: the only one of
/// its level, before everything else, with others below it.
fn take_title(blocks: &mut Vec<Value>, known: Option<&str>) -> Option<String> {
    let first = blocks.iter().position(|block| level(block).is_some())?;
    let text = one_line(&block_text(&blocks[first]));
    let outermost = levels(blocks).first().copied();
    let alone =
        level(&blocks[first]) == outermost && blocks.iter().filter(|block| level(block) == outermost).count() == 1;
    // Level 0 says itself that it is the title, wherever it stands.
    let titled = alone && outermost == Some(0);
    let leads = blocks[..first].iter().all(|block| block_text(block).trim().is_empty());
    let more = blocks[first + 1..].iter().any(|block| level(block).is_some());
    let is_known = known.is_some_and(|known| known.to_lowercase() == text.to_lowercase());
    if !titled && !(leads && more && (alone || is_known) && opener(&text).is_none()) {
        return None;
    }
    let heading = blocks.remove(first);
    carry_over(&heading, blocks, first);
    Some(text)
}

/// Turns lines that open chapters into headings when the text has none, or
/// only its title.
fn promote_openers(blocks: &mut [Value]) {
    let marked: Vec<usize> = (0..blocks.len()).filter(|&i| level(&blocks[i]).is_some()).collect();
    let above = match marked[..] {
        [] => 0,
        [at] if opener(&block_text(&blocks[at])).is_none() => {
            let leads = blocks[..at].iter().all(|block| block_text(block).trim().is_empty());
            level(&blocks[at]).unwrap_or(0).max(1) - i64::from(!leads)
        }
        _ => return,
    };
    let lines: Vec<Option<String>> = blocks.iter().map(lone_line).collect();
    let mut found: Vec<(usize, Opener)> =
        lines.iter().enumerate().filter_map(|(at, line)| Some((at, opener(line.as_ref()?)?))).collect();
    drop_contents(&mut found, &lines, blocks);
    if !found.iter().any(|(_, opener)| opener.rank == Rank::Chapter) {
        let numerals = numerals(&lines, &found);
        found.extend(numerals);
        found.sort_unstable_by_key(|&(at, _)| at);
    }
    let (mut volume, mut part) = (0, 0);
    for (at, opener) in found {
        let level = match opener.rank {
            Rank::Volume => {
                (volume, part) = (1, 0);
                1
            }
            Rank::Part => {
                part = 1;
                volume + 1
            }
            Rank::Chapter | Rank::Between => volume + part + 1,
            Rank::End => 1,
        };
        blocks[at] = heading(above + level, children(&blocks[at]).to_vec());
    }
}

/// The text of a paragraph that is short enough to be a heading.
fn lone_line(block: &Value) -> Option<String> {
    if kind(block) != "paragraph" || is_blank(block) {
        return None;
    }
    let text = block_text(block);
    (text.len() < 500).then_some(text)
}

/// Drops the entries of a table of contents: openers with nothing between them
/// that come again further on.
fn drop_contents(found: &mut Vec<(usize, Opener)>, lines: &[Option<String>], blocks: &[Value]) {
    let adjacent = |a: usize, b: usize| blocks[a + 1..b].iter().all(is_blank);
    let is_entry = |n: usize| {
        let at = found[n].0;
        let next = found.get(n + 1).is_some_and(|&(next, _)| adjacent(at, next));
        let before = n > 0 && adjacent(found[n - 1].0, at);
        (next || before) && found[n + 1..].iter().any(|&(later, _)| lines[later] == lines[at])
    };
    let mut entries = (0..found.len()).map(is_entry).collect::<Vec<_>>().into_iter();
    found.retain(|_| !entries.next().unwrap_or(false));
}

/// Lines that hold only a number and count up from one, with text in between.
/// Every part may start again.
fn numerals(lines: &[Option<String>], parts: &[(usize, Opener)]) -> Vec<(usize, Opener)> {
    let mut found: Vec<(usize, Opener)> = Vec::new();
    let mut next = 1;
    for (at, line) in lines.iter().enumerate() {
        let Some(line) = line.as_ref().filter(|line| line.len() <= 40) else { continue };
        let line = line.trim_matches(|c: char| c.is_whitespace() || "-–—~·()[]".contains(c));
        // "3." can be a chapter. "Three." is a sentence.
        let bare = line.strip_suffix('.').filter(|line| !line.contains(char::is_lowercase));
        let Some((value, "")) = number(bare.unwrap_or(line)) else { continue };
        let last = found.last().map(|&(last, _)| last);
        let new_part = parts.iter().any(|&(part, _)| Some(part) > last && part < at);
        if (value == next || value == 1 && new_part) && last.is_none_or(|last| at - last > 3) {
            found.push((at, Opener { rank: Rank::Chapter, bare: true }));
            next = value + 1;
        }
    }
    let starts_early = found.first().is_some_and(|&(at, _)| at < 40);
    if starts_early && found.len() > 1 { found } else { Vec::new() }
}

/// Joins "Chapter 1" and the title under it when each is a heading of its own.
/// Headings of the levels down to `listed` are known to be titles by themselves.
fn join_titles(blocks: &mut Vec<Value>, listed: i64) {
    let marked: Vec<(usize, i64)> = (0..blocks.len()).filter_map(|at| Some((at, level(&blocks[at])?))).collect();
    let name = |text: String| {
        let bare = Opener { rank: Rank::Chapter, bare: true };
        opener(&text).or_else(|| Title::read(&text).is_bare().then_some(bare))
    };
    let openers: Vec<Option<Opener>> = marked.iter().map(|&(at, _)| name(block_text(&blocks[at]))).collect();
    // Whether the heading before this one is a bare "Chapter 1" that takes it
    // as its title.
    let follows = |n: usize| {
        let Some(before) = n.checked_sub(1) else { return false };
        let ((upper_at, upper), (at, lower)) = (marked[before], marked[n]);
        let Some(name) = openers[before].filter(|name| name.bare) else { return false };
        let is_numbered = matches!(name.rank, Rank::Volume | Rank::Part | Rank::Chapter);
        openers[n].is_none()
            && lower > listed
            && (lower == upper || lower > upper && is_numbered)
            && blocks[upper_at + 1..at].iter().all(is_blank)
    };
    let follows: Vec<bool> = (0..marked.len()).map(follows).collect();
    // A level below the chapters holds their titles only if all of it does.
    // Otherwise its headings stand for parts of a chapter.
    let others = marked.iter().zip(&follows).filter(|(_, follows)| !**follows);
    let mixed: HashSet<i64> = others.map(|((_, level), _)| *level).collect();
    let mut gone = vec![false; blocks.len()];
    for n in 1..marked.len() {
        let ((before, upper), (at, lower)) = (marked[n - 1], marked[n]);
        if !follows[n] || upper != lower && mixed.contains(&lower) {
            continue;
        }
        let title = blocks[at].take();
        let gap = json!({ "type": "text", "text": gap(&block_text(&blocks[before])) });
        let content = children(&blocks[before]).iter().chain([&gap]).chain(children(&title));
        blocks[before]["content"] = content.cloned().collect();
        gone[before + 1..=at].fill(true);
    }
    let mut gone = gone.into_iter();
    blocks.retain(|_| !gone.next().unwrap_or(false));
}

/// What a title says, however it is written: "Chapter 1: Rain", "CHAPTER ONE"
/// above "RAIN" and "1. Rain" agree.
#[derive(Debug, PartialEq)]
pub(crate) struct Title {
    rank: Option<Rank>,
    number: Option<u32>,
    /// Its letters and digits, apart from the number.
    name: String,
}

impl Title {
    pub fn read(line: &str) -> Self {
        let letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
        let line = line.trim();
        if let Some(found) = take_apart(line)
            && found.number.is_some()
        {
            return Self { rank: Some(found.rank), number: found.number, name: letters(found.title) };
        }
        match number(line) {
            Some((value, rest)) if !rest.starts_with(char::is_alphanumeric) => {
                Self { rank: None, number: Some(value), name: letters(rest) }
            }
            _ => Self { rank: None, number: None, name: letters(line) },
        }
    }

    /// Whether both have the same name, and neither has a number or a kind that
    /// speaks against it.
    pub fn agrees(&self, other: &Self) -> bool {
        let number = self.number == other.number;
        self.name == other.name
            && (number || !self.name.is_empty() && (self.number.is_none() || other.number.is_none()))
            && (self.rank == other.rank || self.rank.is_none() || other.rank.is_none())
            && !(self.name.is_empty() && self.number.is_none())
    }

    /// Whether this one goes on where the other, a bare "Chapter 3", ends.
    pub fn completes(&self, other: &Self) -> bool {
        let same_kind = self.rank == other.rank || self.rank.is_none() || other.rank.is_none();
        let longer = self.name.len() > other.name.len() && self.includes(other);
        longer || other.is_bare() && self.number == other.number && same_kind && !self.name.is_empty()
    }

    /// Whether this one has a number or a name that the other lacks.
    pub fn says_more_than(&self, other: &Self) -> bool {
        self.number.is_some() && other.number.is_none()
            || self.rank.is_some() && other.rank.is_none()
            || other.name.is_empty() && !self.name.is_empty()
    }

    pub fn has_number(&self) -> bool {
        self.number.is_some()
    }

    /// "Chapter 3" or "3", with no name of its own.
    pub fn is_bare(&self) -> bool {
        self.number.is_some() && self.name.is_empty()
    }

    /// The name of a part or a volume, which holds chapters.
    pub fn holds_chapters(&self) -> bool {
        matches!(self.rank, Some(Rank::Volume | Rank::Part))
    }

    pub fn is_chapter(&self) -> bool {
        self.rank == Some(Rank::Chapter)
    }

    /// Whether the name of the other one is in this one.
    pub fn includes(&self, other: &Self) -> bool {
        let long_enough = other.name.len() > 3;
        long_enough && self.name.contains(&other.name) && (other.number.is_none() || self.number == other.number)
    }
}

/// What goes between two lines of a title when they become one.
pub(crate) fn gap(before: &str) -> &'static str {
    let before = before.trim_end();
    let word = before.ends_with(|c: char| c.is_alphanumeric() && !is_cjk(c));
    if word && opener(before).is_some_and(|opener| opener.bare) { ": " } else { " " }
}

/// A title in one line.
pub(crate) fn one_line(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !out.is_empty() && !line.is_empty() {
            out.push_str(gap(&out));
        }
        out.push_str(&line);
    }
    out
}

/// An entry of a list, or a paragraph that a word processor made part of one.
pub(crate) struct ListItem {
    pub level: usize,
    pub kind: ListKind,
    pub content: Vec<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ListKind {
    Bullet,
    /// The number of the item, where it is known.
    Ordered(Option<u64>),
    Task(bool),
}

/// Builds nested lists from items that know only their level.
pub(crate) fn lists(items: Vec<ListItem>) -> Vec<Value> {
    let mut items = items.into_iter().peekable();
    let mut out = Vec::new();
    while let Some(level) = items.peek().map(|item| item.level) {
        out.extend(lists_from(&mut items, level));
    }
    out
}

fn lists_from(items: &mut Peekable<IntoIter<ListItem>>, level: usize) -> Vec<Value> {
    let mut groups: Vec<Vec<ListItem>> = Vec::new();
    while let Some(next) = items.peek().map(|item| item.level).filter(|&next| next >= level) {
        if next > level {
            let nested = lists_from(items, next);
            match groups.last_mut().and_then(|group| group.last_mut()) {
                Some(item) => item.content.extend(nested),
                None => groups.push(vec![ListItem { level, kind: ListKind::Bullet, content: nested }]),
            }
        } else if let Some(item) = items.next() {
            match groups.last_mut() {
                Some(group) if continues(group, item.kind) => group.push(item),
                _ => groups.push(vec![item]),
            }
        }
    }
    groups.into_iter().map(list).collect()
}

fn continues(group: &[ListItem], next: ListKind) -> bool {
    match (group.first().map(|item| item.kind), next) {
        (Some(ListKind::Ordered(Some(first))), ListKind::Ordered(Some(number))) => number == first + group.len() as u64,
        (Some(ListKind::Ordered(_)), ListKind::Ordered(_)) => true,
        (Some(ListKind::Task(_)), ListKind::Task(_)) => true,
        (Some(first), next) => first == next,
        (None, _) => false,
    }
}

/// One list. Its first item decides what kind it is.
pub(crate) fn list(items: Vec<ListItem>) -> Value {
    let kind = items.first().map_or(ListKind::Bullet, |item| item.kind);
    let tasks = matches!(kind, ListKind::Task(_));
    let entries = items
        .into_iter()
        .map(|item| {
            let content = after_paragraph(item.content);
            if tasks {
                let checked = item.kind == ListKind::Task(true);
                node("taskItem", Some(json!({ "checked": checked })), content)
            } else {
                node("listItem", None, content)
            }
        })
        .collect();
    match kind {
        ListKind::Bullet => node("bulletList", None, entries),
        ListKind::Ordered(start) => node("orderedList", Some(json!({ "start": start.unwrap_or(1) })), entries),
        ListKind::Task(_) => node("taskList", None, entries),
    }
}

/// The content of a list item, which has to begin with a paragraph.
fn after_paragraph(mut content: Vec<Value>) -> Vec<Value> {
    match content.first().map(kind) {
        Some("paragraph") => {}
        Some("heading") => content[0] = node("paragraph", None, children(&content[0]).to_vec()),
        _ => content.insert(0, node("paragraph", None, Vec::new())),
    }
    content
}

/// Takes off the ballot box that some programs write in place of one to tick.
pub(crate) fn take_box(content: &mut [Value]) -> Option<bool> {
    let text = content.first_mut()?.pointer_mut("/content/0/text")?;
    let (mark, rest) = text.as_str()?.split_at_checked('☐'.len_utf8())?;
    let checked = match mark {
        "☐" => false,
        "☑" | "☒" => true,
        _ => return None,
    };
    let rest = rest.strip_prefix([' ', '\u{a0}', '\t'])?.to_owned();
    *text = rest.into();
    Some(checked)
}

const ROMAN: [(&str, u32); 13] = [
    ("M", 1000),
    ("CM", 900),
    ("D", 500),
    ("CD", 400),
    ("C", 100),
    ("XC", 90),
    ("L", 50),
    ("XL", 40),
    ("X", 10),
    ("IX", 9),
    ("V", 5),
    ("IV", 4),
    ("I", 1),
];

pub(crate) fn to_roman(mut value: u32) -> String {
    let mut out = String::new();
    // Longer numbers than any list or book has would only fill memory.
    value = value.min(9999);
    for (numeral, worth) in ROMAN {
        while value >= worth {
            out.push_str(numeral);
            value -= worth;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;

    fn p(text: &str) -> Value {
        node("paragraph", None, vec![json!({ "type": "text", "text": text })])
    }

    fn h(level: i64, text: &str) -> Value {
        heading(level, vec![json!({ "type": "text", "text": text })])
    }

    fn blank() -> Value {
        node("paragraph", None, Vec::new())
    }

    fn outline(blocks: Vec<Value>) -> (Option<String>, Vec<String>) {
        let found = split(blocks, Imported::default());
        let sections = found.sections.iter();
        let show = |s: &ImportedSection| format!("{} {} | {}", s.level, s.title, plain(&s.doc).replace('\n', " / "));
        (found.title, sections.map(show).collect())
    }

    #[test]
    fn splits_at_the_two_outermost_levels() {
        let (title, sections) =
            outline(vec![h(2, "One"), p("a"), h(3, "Inner"), p("b"), h(5, "Deep"), p("c"), h(2, "Two")]);
        assert_eq!(title, None);
        assert_eq!(sections, ["1 One | a", "2 Inner | b / Deep / c", "1 Two | "]);
    }

    #[test]
    fn finds_the_title() {
        let (title, sections) = outline(vec![h(1, "The Harbour"), p("For Mai"), h(2, "Rain"), p("a"), h(2, "Sun")]);
        assert_eq!(title.as_deref(), Some("The Harbour"));
        assert_eq!(sections, ["1  | For Mai", "1 Rain | a", "1 Sun | "]);

        // A lone chapter is not the title of its scenes.
        let (title, sections) = outline(vec![h(1, "Chapter 1"), h(2, "Dawn"), p("a"), h(2, "Dusk")]);
        assert_eq!(title, None);
        assert_eq!(sections, ["1 Chapter 1 | ", "2 Dawn | a", "2 Dusk | "]);
    }

    #[test]
    fn marks_chapters_nobody_marked() {
        let (title, sections) = outline(vec![
            p("Prologue"),
            p("It began."),
            p("PART ONE"),
            p("Chapter 1"),
            p("Part of him wanted to leave."),
            blank(),
            p("Chapter Two: Fog"),
            p("b"),
            p("PART TWO"),
            p("Chapter Three"),
            p("c"),
            p("Epilogue"),
            p("d"),
        ]);
        assert_eq!(title, None);
        assert_eq!(
            sections,
            [
                "1 Prologue | It began.",
                "1 PART ONE | ",
                "2 Chapter 1 | Part of him wanted to leave.",
                "2 Chapter Two: Fog | b",
                "1 PART TWO | ",
                "2 Chapter Three | c",
                "1 Epilogue | d"
            ]
        );
    }

    #[test]
    fn leaves_a_typed_table_of_contents_alone() {
        let (_, sections) =
            outline(vec![p("Contents"), p("Chương 1"), p("Chương 2"), p("Chương 1"), p("a"), p("Chương 2"), p("b")]);
        assert_eq!(sections, ["1  | Contents / Chương 1 / Chương 2", "1 Chương 1 | a", "1 Chương 2 | b"]);
    }

    #[test]
    fn takes_plain_numbers_that_count_up_as_chapters() {
        let text = |n: usize| (0..5).map(move |i| p(&format!("text {n} {i}")));
        let mut blocks = vec![p("1")];
        blocks.extend(text(1));
        blocks.push(p("2."));
        blocks.extend(text(2));
        assert_eq!(outline(blocks).1.len(), 2);

        let (_, sections) = outline(vec![p("One."), p("Two."), p("Three."), p("Go!")]);
        assert_eq!(sections.len(), 1);
    }

    #[test]
    fn joins_a_chapter_number_and_its_title() {
        let (_, sections) =
            outline(vec![h(1, "Chapter 1"), h(2, "The Storm"), p("a"), h(1, "第二章"), blank(), h(2, "风暴"), p("b")]);
        assert_eq!(sections, ["1 Chapter 1: The Storm | a", "1 第二章 风暴 | b"]);
        assert_eq!(one_line("Chapter One\nThe  Storm"), "Chapter One: The Storm");
    }

    #[test]
    fn reaches_chapters_below_two_other_levels() {
        let (_, sections) = outline(vec![
            h(1, "Book One"),
            h(2, "Part One"),
            h(3, "Chapter 1"),
            p("a"),
            h(4, "A letter"),
            h(1, "Book Two"),
        ]);
        assert_eq!(sections, ["1 Book One | ", "2 Part One | ", "3 Chapter 1 | a / A letter", "1 Book Two | "]);
    }

    #[test]
    fn turns_ornaments_into_scene_breaks() {
        for text in ["* * *", "***", "#", "⁂", "~", "---", "—", "◇◇◇", "＊　＊　＊", "· · ·", "_____"]
        {
            assert!(is_ornament(&p(text)), "{text}");
        }
        for text in ["", "...", "……", "-_-", "······", "* note", "1", "?", "x"] {
            assert!(!is_ornament(&p(text)), "{text}");
        }
        let doc = document(vec![blank(), p("a"), blank(), p("***"), blank(), p("b"), blank()]);
        let kinds: Vec<&str> = children(&doc).iter().map(kind).collect();
        assert_eq!(kinds, ["paragraph", "horizontalRule", "paragraph"]);
    }

    #[test]
    fn footnotes_and_comments_leave_the_heading() {
        let comment = json!({ "type": "comment", "attrs": { "id": "1", "text": "Good", "at": 0 } });
        let title = heading(
            1,
            vec![
                json!({ "type": "text", "text": "Dawn", "marks": [comment] }),
                json!({ "type": "footnote", "attrs": { "text": "Early." } }),
            ],
        );
        let found = split(vec![title, p("The sun rose.")], Imported::default());
        assert_eq!(found.sections[0].title, "Dawn");
        let content = children(&found.sections[0].doc)[0]["content"].clone();
        assert_eq!(content[0]["attrs"]["text"], "Early.");
        assert_eq!((&content[1]["text"], &content[1]["marks"][0]), (&json!("The"), &comment));
        assert_eq!(content[2]["text"], " sun rose.");
    }

    #[test]
    fn nests_lists() {
        let item = |level, kind, text| ListItem { level, kind, content: vec![p(text)] };
        let ordered = |n| ListKind::Ordered(Some(n));
        let built = lists(vec![
            item(0, ListKind::Bullet, "a"),
            item(1, ordered(3), "b"),
            item(1, ordered(4), "c"),
            item(0, ListKind::Bullet, "d"),
            item(0, ordered(1), "e"),
        ]);
        assert_eq!(built.len(), 2);
        let inner = &built[0]["content"][0]["content"][1];
        assert_eq!((kind(inner), &inner["attrs"]["start"]), ("orderedList", &json!(3)));
        assert_eq!(children(inner).len(), 2);
        assert_eq!(children(&built[0]).len(), 2);
    }

    #[test]
    fn writes_roman_numerals() {
        assert_eq!([4, 9, 14, 1990].map(to_roman), ["IV", "IX", "XIV", "MCMXC"]);
    }
}
