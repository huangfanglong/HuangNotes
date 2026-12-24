//! The table of contents of a book, and where its chapters begin in the pages.

use std::mem::take;

use serde_json::{Value, json};

use super::read::Item;
use crate::docx::package::Package;
use crate::docx::xml::{self, Element};
use crate::html::dom::{Dom, Id};
use crate::html::parse::collapse;
use crate::html::url;
use crate::outline::{Title, gap, heading, is_blank, level, one_line};
use crate::text::block_text;
use crate::{children, kind};

/// A line of the table of contents.
#[derive(PartialEq)]
pub(super) struct Entry {
    pub title: String,
    /// The path of a page in small letters.
    pub path: String,
    /// The id of the element where the chapter begins, or an empty string.
    pub anchor: String,
    pub depth: i64,
}

impl Entry {
    fn new(title: &str, base: &str, target: &str, depth: i64) -> Option<Self> {
        let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
        let title = collapse(title);
        let path = if path.is_empty() { base.to_owned() } else { url::join(base, &url::decode(path)) };
        (!title.is_empty()).then(|| Self { title, path: path.to_lowercase(), anchor: url::decode(anchor), depth })
    }
}

/// Deeper levels of a table of contents count as this one.
const MAX_DEPTH: i64 = 6;

/// The table of contents of EPUB 3, or that of EPUB 2.
pub(super) fn read(package: &mut Package, opf: &Element, items: &[Item]) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(nav) = items.iter().find(|item| item.is_nav())
        && let Ok(Some(text)) = package.text(&nav.path)
    {
        let dom = Dom::parse(&text, true);
        let is_toc =
            |&id: &Id| dom.name(id) == "nav" && dom.attr(id, "epub:type").is_none_or(|kind| kind.contains("toc"));
        if let Some(toc) = dom.descendants(Dom::ROOT).find(is_toc) {
            read_nav(&dom, toc, &nav.path, 0, &mut out);
        }
    }
    if out.is_empty() {
        let id = opf.child("spine").and_then(|spine| spine.attr("toc"));
        let ncx = items
            .iter()
            .find(|item| Some(&item.id) == id.as_ref())
            .or_else(|| items.iter().find(|item| item.mime == "application/x-dtbncx+xml"));
        if let Some(ncx) = ncx
            && let Ok(Some(text)) = package.text(&ncx.path)
            && let Ok(root) = xml::parse(&text, &ncx.path)
            && let Some(map) = root.child("navMap")
        {
            read_ncx(map, &ncx.path, 1, &mut out);
        }
    }
    out.dedup_by(|a, b| (&a.title, &a.path, &a.anchor) == (&b.title, &b.path, &b.anchor));
    out
}

fn read_nav(dom: &Dom, id: Id, path: &str, depth: i64, out: &mut Vec<Entry>) {
    for &child in dom.children(id) {
        match dom.name(child) {
            "ol" | "ul" if depth < 100 => read_nav(dom, child, path, depth + 1, out),
            "a" => {
                let target = dom.attr(child, "href").unwrap_or("");
                out.extend(Entry::new(&label(dom, child), path, target, depth.clamp(1, MAX_DEPTH)));
            }
            "li" | "div" | "p" | "span" if depth < 100 => read_nav(dom, child, path, depth, out),
            _ => {}
        }
    }
}

fn label(dom: &Dom, id: Id) -> String {
    let piece = |id: Id| match dom.name(id) {
        "br" => " ",
        "img" => dom.attr(id, "alt").unwrap_or(""),
        _ => dom.text(id).unwrap_or(""),
    };
    dom.descendants(id).map(piece).collect()
}

fn read_ncx(parent: &Element, path: &str, depth: i64, out: &mut Vec<Entry>) {
    for point in parent.elements().filter(|child| child.name() == "navPoint") {
        let title = point.child("navLabel").and_then(|label| label.child("text")).map(Element::text);
        let target = point.child("content").and_then(|content| content.attr("src"));
        out.extend(Entry::new(&title.unwrap_or_default(), path, &target.unwrap_or_default(), depth.min(MAX_DEPTH)));
        read_ncx(point, path, depth + 1, out);
    }
}

/// A line near the start of a chapter that can be part of its title.
struct Line {
    at: usize,
    text: String,
    is_heading: bool,
}

impl Line {
    /// Whether a paragraph can be the beginning of the text.
    fn is_prose(&self, label: &str) -> bool {
        let is_end = |c: &char| ".!?…,;:。！？，；：”\"’'」』".contains(*c);
        let end = self.text.chars().next_back().filter(is_end);
        !self.is_heading && end.is_some_and(|end| !label.ends_with(end)) && !Title::read(&self.text).is_bare()
    }
}

/// The lines up to the first long paragraph.
fn first_lines(blocks: &[Value], from: usize) -> Vec<Line> {
    let mut out = Vec::new();
    for (at, block) in blocks.iter().enumerate().skip(from).take(16) {
        let text = one_line(&block_text(block));
        let is_heading = level(block).is_some();
        match kind(block) {
            "paragraph" | "heading" | "figure" | "horizontalRule" if text.is_empty() => {}
            "heading" => out.push(Line { at, text, is_heading }),
            "paragraph" if text.chars().count() < 120 => out.push(Line { at, text, is_heading }),
            _ => break,
        }
    }
    out.truncate(6);
    out
}

fn join(lines: &[Line]) -> String {
    one_line(&lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n"))
}

/// Where a chapter begins.
struct Start {
    /// Its title goes before this block.
    at: usize,
    headings: Vec<Value>,
    /// The blocks that said the same.
    replaced: Vec<usize>,
}

impl Start {
    /// The next chapter begins at this block or later.
    fn end(&self) -> usize {
        self.replaced.last().map_or(self.at, |last| last + 1)
    }

    fn find(blocks: &[Value], at: usize, entry: &Entry) -> Self {
        let label = Title::read(&entry.title);
        let lines = first_lines(blocks, at);
        let mut start = Self { at, headings: Vec::new(), replaced: Vec::new() };
        let title = if let Some((from, to)) = matching(&lines, &label, &entry.title) {
            let above = &lines[..from];
            if above.first().is_some_and(|line| Title::read(&line.text).holds_chapters()) {
                // The page names a part that the table of contents leaves out.
                start.replace(blocks, above, &join(above), entry.depth);
                start.at = lines[from].at;
            }
            let own = join(&lines[from..to]);
            let title = if Title::read(&own).says_more_than(&label) { own } else { entry.title.clone() };
            start.replace(blocks, &lines[from..to], &title, entry.depth);
            return start;
        } else if let Some(line) = lines.first() {
            let own = Title::read(&line.text);
            let is_name = line.is_heading || own.is_chapter();
            let more = blocks[line.at + 1..].iter().filter(|block| level(block).is_some());
            let has_more_chapters = || more.clone().any(|block| Title::read(&block_text(block)).is_chapter());
            match () {
                _ if is_name && own.completes(&label) => Some(line.text.clone()),
                _ if line.is_heading && label.includes(&own) => Some(entry.title.clone()),
                // The table of contents has the name, and the page the number.
                _ if own.is_bare() && !own.holds_chapters() && !label.has_number() && !has_more_chapters() => {
                    Some(format!("{}{}{}", line.text, gap(&line.text), entry.title))
                }
                _ => None,
            }
        } else {
            None
        };
        match title {
            Some(title) => start.replace(blocks, &lines[..1], &title, entry.depth),
            None => start.replace(blocks, &[], &entry.title, entry.depth),
        }
        start
    }

    /// Adds a heading that stands for some lines and has their footnotes.
    fn replace(&mut self, blocks: &[Value], lines: &[Line], title: &str, depth: i64) {
        let notes = lines.iter().flat_map(|line| children(&blocks[line.at])).filter(|node| kind(node) == "footnote");
        let content = std::iter::once(json!({ "type": "text", "text": title })).chain(notes.cloned());
        self.headings.push(heading(depth, content.collect()));
        self.replaced.extend(lines.iter().map(|line| line.at));
    }
}

/// The lines that together say what the table of contents does. They can come
/// after others, such as the name of the part.
fn matching(lines: &[Line], label: &Title, text: &str) -> Option<(usize, usize)> {
    let count = lines.iter().take_while(|line| !line.is_prose(text)).count();
    let ends = |from: usize| (from + 1..=count.min(from + 4)).map(move |to| (from, to));
    (0..count).flat_map(ends).find(|&(from, to)| label.agrees(&Title::read(&join(&lines[from..to]))))
}

/// Puts the titles of the chapters where they begin, in place of the lines that
/// say the same. The other headings of the page go below the levels down to
/// `deepest`. The entries are in the order of the blocks they lead to.
pub(super) fn begin_chapters(blocks: &mut Vec<Value>, entries: &[(usize, &Entry)], deepest: i64) {
    let mut starts: Vec<Start> = Vec::new();
    let mut from = 0;
    for (number, &(at, entry)) in entries.iter().enumerate() {
        let at = title_above(blocks, from, at.clamp(from, blocks.len()), entry);
        let later = entries[number + 1..].iter().map(|&(next, _)| next);
        let until = later.filter(|&next| next > at).min().unwrap_or(blocks.len()).min(blocks.len());
        let start = Start::find(&blocks[..until], at, entry);
        from = start.end();
        starts.push(start);
    }
    let mut replaced = vec![false; blocks.len()];
    starts.iter().flat_map(|start| &start.replaced).for_each(|&at| replaced[at] = true);
    let mut starts = starts.into_iter().peekable();
    let mut out = Vec::with_capacity(blocks.len() + entries.len());
    for (at, mut block) in take(blocks).into_iter().enumerate() {
        while let Some(start) = starts.next_if(|start| start.at <= at) {
            out.extend(start.headings);
        }
        if replaced[at] {
            continue;
        }
        if let Some(level) = level(&block) {
            block["attrs"]["level"] = (deepest + level.max(1)).into();
        }
        out.push(block);
    }
    out.extend(starts.flat_map(|start| start.headings));
    *blocks = out;
}

/// Some books point to the paragraph below a title.
fn title_above(blocks: &[Value], from: usize, at: usize, entry: &Entry) -> usize {
    let above = blocks[from..at].iter().rposition(|block| !is_blank(block)).map(|above| from + above);
    let is_title = |&above: &usize| {
        let agrees = Title::read(&entry.title).agrees(&Title::read(&block_text(&blocks[above])));
        level(&blocks[above]).is_some() && agrees
    };
    above.filter(is_title).unwrap_or(at)
}
