//! Footnotes: which links refer to one, and where its text is.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::css::Sheet;
use super::dom::{Dom, Id};
use super::parse::collapse;
use super::url;
use crate::inline::Script;

/// A page of a book, or a web page by itself.
pub(crate) struct Page {
    /// Where the page lies in its book. Links between pages are relative to it.
    pub path: String,
    pub dom: Dom,
    pub sheet: Rc<Sheet>,
}

/// The footnotes of one page.
#[derive(Default)]
pub(crate) struct Notes {
    /// Elements that a footnote takes the place of, with its text.
    pub references: HashMap<Id, String>,
    /// The words the footnotes were made of, and elements with nothing else in
    /// them.
    pub consumed: HashSet<Id>,
}

struct Note {
    text: String,
    /// The pieces of text and line breaks it was made of.
    parts: Vec<Id>,
}

/// A longer note, in bytes, is a chapter that somebody linked to.
const MAX_NOTE: usize = 20_000;
/// The same for a note that nothing but its small number shows to be one.
const MAX_GUESS: usize = 4_000;
/// The same in elements and pieces of text.
const MAX_NODES: usize = 5_000;

type Place = (usize, Id);

struct Finder<'a> {
    pages: &'a [Page],
    paths: HashMap<&'a str, usize>,
    /// Elements by page and id.
    targets: HashMap<(usize, &'a str), Id>,
}

/// Finds the footnotes in the pages of a book.
pub(crate) fn find(pages: &[Page]) -> Vec<Notes> {
    let mut finder = Finder { pages, paths: HashMap::new(), targets: HashMap::new() };
    for (number, page) in pages.iter().enumerate() {
        finder.paths.insert(&page.path, number);
        for id in page.dom.descendants(Dom::ROOT) {
            let name = page.dom.attr(id, "name").filter(|_| page.dom.name(id) == "a");
            for anchor in page.dom.attr(id, "id").into_iter().chain(name) {
                finder.targets.entry((number, anchor)).or_insert(id);
            }
        }
    }
    let links: Vec<(Place, Place)> = (0..pages.len()).flat_map(|p| finder.references(p)).collect();
    let starts: HashSet<Place> = links.iter().map(|&(_, target)| target).collect();
    let mut notes: Vec<Notes> = pages.iter().map(|_| Notes::default()).collect();
    for (link, target) in links {
        let Some(note) = finder.note(link, target, &starts) else { continue };
        notes[link.0].references.insert(finder.whole_reference(link), note.text);
        notes[target.0].consumed.extend(note.parts);
    }
    for (page, notes) in pages.iter().zip(&mut notes) {
        clear_away(&page.dom, &mut notes.consumed);
    }
    notes
}

impl<'a> Finder<'a> {
    /// Links of a page that look like references to a footnote.
    fn references(&self, number: usize) -> Vec<(Place, Place)> {
        let dom = &self.pages[number].dom;
        let links = dom.descendants(Dom::ROOT).filter(|&id| dom.name(id) == "a");
        links
            .filter_map(|id| {
                let link = (number, id);
                let target = self.target(link)?;
                let holder = (target.0, holder(&self.pages[target.0].dom, target.1)?);
                let forward = target.0 > number || target.0 == number && target.1 > id;
                let looks_so = || {
                    let stands_so = forward && is_marker(&dom.content(id)) && follows_words(dom, id);
                    stands_so && (self.is_raised(link) || self.leads_back(holder, link))
                };
                (says_reference(dom, id) || looks_so()).then_some((link, target))
            })
            .collect()
    }

    /// The element a link inside the book leads to.
    fn target(&self, (number, id): Place) -> Option<Place> {
        let href = self.pages[number].dom.attr(id, "href")?;
        let (path, anchor) = href.split_once('#')?;
        let page = match path {
            "" => number,
            _ => {
                let path = url::join(&self.pages[number].path, &url::decode(path));
                *self.paths.get(path.as_str())?
            }
        };
        let decoded = url::decode(anchor);
        let id = self.targets.get(&(page, anchor)).or_else(|| self.targets.get(&(page, &decoded)))?;
        Some((page, *id))
    }

    /// Superscript, or in brackets.
    fn is_raised(&self, (number, id): Place) -> bool {
        let Page { dom, sheet, .. } = &self.pages[number];
        let raised = |id: Id| dom.name(id) == "sup" || sheet.style(dom, id).look.script == Some(Script::Super);
        let content = dom.content(id);
        raised(id)
            || dom.parent(id).is_some_and(raised)
            || dom.descendants(id).any(raised)
            || content.trim().starts_with(['[', '〔', '［'])
    }

    /// Whether a note has a link back to the place that refers to it.
    fn leads_back(&self, (number, holder): Place, link: Place) -> bool {
        let dom = &self.pages[number].dom;
        std::iter::once(holder)
            .chain(dom.descendants(holder))
            .filter(|&id| dom.name(id) == "a")
            .any(|id| self.target((number, id)).is_some_and(|back| self.touches(back, link)))
    }

    /// Whether one element is, holds or lies in the other.
    fn touches(&self, a: Place, b: Place) -> bool {
        let dom = &self.pages[a.0].dom;
        let within = |mut inner: Id, outer: Id| loop {
            if inner == outer {
                return true;
            }
            match dom.parent(inner) {
                Some(parent) => inner = parent,
                None => return false,
            }
        };
        a.0 == b.0 && (within(a.1, b.1) || within(b.1, a.1))
    }

    /// `<sup>[<a>1</a>]</sup>` is a reference as a whole.
    fn whole_reference(&self, (number, id): Place) -> Id {
        let dom = &self.pages[number].dom;
        let own = dom.content(id);
        let has_only_brackets = |parent: Id| {
            let content = dom.content(parent);
            let around = content.split_once(&own).map(|(before, after)| (before.trim(), after.trim()));
            matches!(around, Some(("", "") | ("[", "]") | ("(", ")") | ("〔", "〕") | ("［", "］") | ("（", "）")))
        };
        let mut whole = id;
        while let Some(parent) = dom.parent(whole)
            && matches!(dom.name(parent), "sup" | "span" | "small" | "font")
            && dom.descendants(parent).filter(|&id| dom.name(id) == "a").count() == 1
            && has_only_brackets(parent)
        {
            whole = parent;
        }
        whole
    }

    fn note(&self, link: Place, target: Place, starts: &HashSet<Place>) -> Option<Note> {
        let dom = &self.pages[target.0].dom;
        let holder = holder(dom, target.1)?;
        let from = if is_inline(dom.name(target.1)) { target.1 } else { holder };
        // Old pages have the text and its notes in one element. A note ends there
        // with its paragraph.
        let shared = self.touches(link, (target.0, holder));
        if shared && from == holder {
            return None;
        }
        let mut text = String::new();
        let mut parts = number_before(dom, holder, from);
        let mut led_back = false;
        let mut breaks = 0;
        let mut skipped: Option<Id> = None;
        for id in dom.descendants(holder).skip_while(|&id| from != holder && id != from) {
            let is_skipped = skipped.is_some_and(|skipped| self.touches((target.0, id), (target.0, skipped)));
            if !is_skipped {
                skipped = None;
                // Several notes can share one paragraph: this one ends where the
                // next begins.
                let is_next = id != target.1 && starts.contains(&(target.0, id));
                let is_next = is_next && !dom.descendants(id).any(|inner| inner == target.1);
                let has_words = text.contains(char::is_alphanumeric);
                let is_over = shared && has_words && (breaks > 1 || is_block(dom, id));
                if is_next || is_over || text.len() > MAX_NOTE {
                    break;
                }
            }
            if matches!(dom.name(id), "" | "br") {
                parts.push(id);
            }
            if is_skipped {
                continue;
            }
            match dom.name(id) {
                "a" if self.is_back_link((target.0, id), link, &text) => {
                    led_back |= is_marker(&dom.content(id));
                    skipped = Some(id);
                }
                "rp" | "script" | "style" => skipped = Some(id),
                "rt" => {
                    text.push_str(&format!("({})", dom.content(id).trim()));
                    skipped = Some(id);
                }
                "br" => {
                    text.push('\u{2028}');
                    breaks += 1;
                }
                _ if is_block(dom, id) => text.push('\u{2028}'),
                _ => {
                    let piece = dom.text(id).unwrap_or("");
                    text.push_str(piece);
                    breaks = if piece.trim().is_empty() { breaks } else { 0 };
                }
            }
        }
        let lines = text.split('\u{2028}').map(collapse).filter(|line| !line.is_empty());
        let lines = lines.collect::<Vec<_>>().join("\n");
        let text = lines.trim_start_matches(['^', ' ']);
        // What is left of "1. " or "[1] " when the number was the way back.
        let rest = text.strip_prefix(['.', ')', ']', ':']).filter(|rest| rest.starts_with([' ', '\n']));
        let marker = self.pages[link.0].dom.content(link.1);
        let text = match led_back {
            true => rest.map_or(text, str::trim_start).to_owned(),
            false => without_marker(text, &marker),
        };
        let is_sure = says_reference(&self.pages[link.0].dom, link.1) || self.leads_back((target.0, holder), link);
        let limit = if is_sure { MAX_NOTE } else { MAX_GUESS };
        (!text.is_empty() && text.len() <= limit).then_some(Note { text, parts })
    }

    /// `before` is the text of the note up to the link.
    fn is_back_link(&self, id: Place, link: Place, before: &str) -> bool {
        let dom = &self.pages[id.0].dom;
        if self.target(id).is_some_and(|back| self.touches(back, link)) {
            return true;
        }
        let content = dom.content(id.1);
        let arrow = |c: char| "↩↑⏎←^⬆\u{fe0e}\u{fe0f}[]() ".contains(c);
        let opens = !before.contains(char::is_alphanumeric) && is_marker(&content);
        dom.attr(id.1, "href").is_some_and(|href| href.contains('#')) && (opens || content.trim().chars().all(arrow))
    }
}

/// The nearest block around the start of a note.
fn holder(dom: &Dom, target: Id) -> Option<Id> {
    let mut at = target;
    while is_inline(dom.name(at)) {
        at = dom.parent(at)?;
    }
    if matches!(dom.name(at), "td" | "th") {
        at = dom.parent(at)?;
    }
    let fits = matches!(dom.name(at), "p" | "li" | "div" | "aside" | "section" | "dd" | "tr" | "blockquote");
    let mut inside = dom.descendants(at).take(MAX_NODES);
    let plain = fits && !inside.by_ref().any(|id| matches!(dom.name(id), "h1" | "h2" | "h3"));
    (plain && dom.descendants(at).nth(MAX_NODES).is_none()).then_some(at)
}

/// Whether words stand before a link in its paragraph. The numbers in a table
/// of contents come first.
fn follows_words(dom: &Dom, link: Id) -> bool {
    let mut at = link;
    while let Some(parent) = dom.parent(at) {
        let children = dom.children(parent);
        let place = children.iter().position(|&child| child == at).unwrap_or(0);
        if children[..place].iter().rev().any(|&child| has_words(dom, child)) {
            return true;
        }
        if !is_inline(dom.name(parent)) {
            return false;
        }
        at = parent;
    }
    false
}

/// Whether an element has words that are not in a link.
fn has_words(dom: &Dom, id: Id) -> bool {
    let is_link = dom.name(id) == "a" && dom.attr(id, "href").is_some();
    let own = dom.text(id).is_some_and(|text| text.contains(char::is_alphanumeric));
    own || !is_link && dom.children(id).iter().any(|&child| has_words(dom, child))
}

/// The number that can stand before the place a note is linked by, as in
/// `<p>1. <a id="n1"></a>Text</p>`.
fn number_before(dom: &Dom, holder: Id, from: Id) -> Vec<Id> {
    if from == holder {
        return Vec::new();
    }
    let before: Vec<Id> = dom.descendants(holder).take_while(|&id| id != from).collect();
    let line = before.into_iter().rev().take_while(|&id| dom.text(id).is_some() || is_inline(dom.name(id)));
    let line: Vec<Id> = line.filter(|&id| dom.text(id).is_some()).collect();
    let text: String = line.iter().rev().filter_map(|&id| dom.text(id)).collect();
    if text.trim().is_empty() || is_marker(&text) { line } else { Vec::new() }
}

fn is_block(dom: &Dom, id: Id) -> bool {
    !matches!(dom.name(id), "" | "br" | "img") && !is_inline(dom.name(id))
}

fn is_inline(name: &str) -> bool {
    matches!(
        name,
        "a" | "span"
            | "sup"
            | "sub"
            | "i"
            | "b"
            | "em"
            | "strong"
            | "small"
            | "font"
            | "u"
            | "cite"
            | "code"
            | "q"
            | "ruby"
            | "mark"
            | "bdi"
            | "abbr"
            | "s"
            | "del"
            | "ins"
            | "tt"
            | "kbd"
    )
}

/// Whether the markup names the link a reference to a note.
fn says_reference(dom: &Dom, id: Id) -> bool {
    let has = |id: Id, attr: &str, words: &[&str]| {
        dom.attr(id, attr).is_some_and(|value| {
            let value = value.to_ascii_lowercase();
            value.split_ascii_whitespace().any(|part| words.contains(&part))
        })
    };
    const CLASSES: &[&str] = &[
        "footnote-ref",
        "footnoteref",
        "footnote-reference",
        "footnote_ref",
        "footnote-anchor",
        "noteref",
        "note-ref",
        "fnref",
        "fn-ref",
        "endnote-ref",
        "endnoteref",
    ];
    let word = dom
        .attr(id, "style")
        .is_some_and(|style| style.contains("mso-footnote-id") || style.contains("mso-endnote-id"));
    // Word marks the way back the same way.
    let back = dom.attr(id, "href").is_some_and(|href| href.contains("ref"));
    has(id, "epub:type", &["noteref"])
        || has(id, "role", &["doc-noteref"])
        || dom.attr(id, "data-footnote-ref").is_some()
        || word && !back
        || has(id, "class", CLASSES)
        || dom.parent(id).is_some_and(|parent| has(parent, "class", CLASSES))
}

/// "1", "[12]", "*", "†", "iv", "注3"
fn is_marker(text: &str) -> bool {
    let text = text.trim_matches(|c: char| c.is_whitespace() || "[]()〔〕［］（）.^:".contains(c));
    let text = text.strip_prefix(['注', '註']).unwrap_or(text);
    let count = text.chars().count();
    (1..=4).contains(&count)
        && (text.chars().all(char::is_numeric)
            || text.chars().all(|c| "*†‡§¶‖#※＊".contains(c))
            || text.chars().all(|c| "ivxlc".contains(c))
            || count == 1 && text.chars().all(char::is_alphabetic))
}

/// Drops the number that a note repeats before its text.
fn without_marker(text: &str, marker: &str) -> String {
    let brackets = |c: char| c.is_whitespace() || "[]()〔〕［］（）.^:".contains(c);
    let marker = marker.trim_matches(brackets);
    let rest = text.trim_start_matches(brackets).strip_prefix(marker).filter(|_| !marker.is_empty());
    let rest = rest.filter(|rest| !rest.starts_with(char::is_alphanumeric));
    let rest = rest.map(|rest| rest.trim_start_matches(|c| brackets(c) || "、．-–—".contains(c)));
    rest.filter(|rest| !rest.is_empty()).unwrap_or(text).to_owned()
}

fn is_notes_title(dom: &Dom, id: Id) -> bool {
    const TITLES: &[&str] = &[
        "notes",
        "footnotes",
        "endnotes",
        "references",
        "chú thích",
        "ghi chú",
        "注",
        "注释",
        "注釋",
        "註釋",
        "注解",
        "脚注",
        "腳註",
        "尾注",
        "尾註",
    ];
    let title = dom.content(id).trim().trim_end_matches(':').to_lowercase();
    matches!(dom.name(id), "h1" | "h2" | "h3" | "h4" | "h5" | "h6") && TITLES.contains(&&*title)
}

/// Whether an element has nothing to show.
fn is_void(dom: &Dom, id: Id) -> bool {
    std::iter::once(id).chain(dom.descendants(id)).all(|id| match dom.name(id) {
        "" => dom.text(id).is_none_or(|text| text.trim().is_empty()),
        "img" | "image" | "svg" | "math" | "video" | "audio" | "object" | "hr" => false,
        _ => true,
    })
}

/// Adds the elements that are empty without the notes, and what stood above
/// the notes: a rule, a heading "Notes".
fn clear_away(dom: &Dom, consumed: &mut HashSet<Id>) {
    let mut parents: BTreeSet<Id> = consumed.iter().filter_map(|&id| dom.parent(id)).collect();
    // Most children come after their parents, so this goes from the inside out.
    while let Some(parent) = parents.pop_last() {
        let mut lead: Vec<Id> = Vec::new();
        let (mut notes, mut empty) = (false, true);
        for &id in dom.children(parent) {
            if consumed.contains(&id) {
                notes = true;
            } else if dom.name(id) == "hr" || is_notes_title(dom, id) {
                if notes {
                    consumed.extend(lead.drain(..));
                }
                notes = false;
                lead.push(id);
            } else if !is_void(dom, id) {
                lead.clear();
                (notes, empty) = (false, false);
            }
        }
        if notes {
            consumed.extend(lead.drain(..));
        }
        let whole = matches!(dom.name(parent), "body" | "html" | "");
        if empty && lead.is_empty() && !whole && consumed.insert(parent) {
            parents.extend(dom.parent(parent));
        }
    }
}
