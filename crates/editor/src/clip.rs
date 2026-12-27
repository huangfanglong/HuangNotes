//! What is copied from a text, and what is pasted into one.

use std::cell::RefCell;
use std::time::{SystemTime, UNIX_EPOCH};

use huangnotes_base::types::FileInfo;
use huangnotes_doc::html::{self, HtmlOptions, Rendered};
use huangnotes_doc::{ImportedMedia, ImportedSource, markdown};
use serde_json::{Value, json};

use crate::commands::{is_in, set_link};
use crate::edit::Edit;
use crate::model::{Fragment, Kind, MarkKind, Marks, Match, Node, Slice};
use crate::select::Selection;
use crate::state::State;
use crate::typing;

/// The name of a picture that has to be fetched before it can be shown begins with this.
pub const FETCH: &str = "fetch:";

/// The longest HTML that the clipboard gives back.
const LONGEST: usize = 3 << 20;

/// What is taken out of a text, with its two forms for other programs.
pub struct Copied {
    pub text: String,
    pub html: String,
    /// Under this name the HTML is known again.
    pub name: String,
    slice: Slice,
}

/// What came from the clipboard, with the pictures that aren't stored yet.
#[derive(Default)]
pub struct Found {
    pub slice: Slice,
    pub pictures: Vec<(String, ImportedSource)>,
    /// A program for writing code has copied it, which may say in what language it is.
    pub code: bool,
}

type Named = Option<(String, Slice)>;

thread_local! {
    /// What was copied last, and what was dragged out of the window last. They come back
    /// without loss, however long they are.
    static LAST: RefCell<[Named; 2]> = const { RefCell::new([None, None]) };
}

impl Copied {
    /// Keeps it for when it comes back.
    pub fn keep(&self, dragged: bool) {
        let named = Some((self.name.clone(), self.slice.clone()));
        LAST.with_borrow_mut(|last| last[usize::from(dragged)] = named);
    }
}

fn fresh_name() -> String {
    format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos()))
}

/// The plain words of a piece, with an empty line between paragraphs.
fn words(content: &Fragment) -> String {
    let doc = Node::new(Kind::Doc, content.clone());
    doc.text_between(0, content.size(), "\n\n", &|node| match node.kind() {
        Kind::HorizontalRule => "* * *".into(),
        Kind::HardBreak => "\n".into(),
        _ => String::new(),
    })
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescaped(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

/// What is selected. Nothing if that is nothing.
pub fn copy(state: &State) -> Option<Copied> {
    let (doc, selection) = (state.doc(), state.selection());
    if selection.is_empty(doc) {
        return None;
    }
    let slice = selection.content(doc);
    let text = words(&slice.content);
    // Of a few words in a list, other programs get the words and not a list.
    let (mut content, mut open) = (slice.content.clone(), slice.open_start.min(slice.open_end));
    while let Some(only) = content.first().filter(|node| open > 1 && content.len() == 1 && node.len() == 1) {
        content = only.content().clone();
        open -= 1;
    }
    if content.first().is_some_and(|node| node.kind().is_inline()) {
        content = Node::new(Kind::Paragraph, content).into();
    }
    let options = HtmlOptions {
        media_url: &|_, _| None,
        note_url: &|_| None,
        scene_break: "* * *",
        heading_shift: 0,
        xhtml: false,
        lazy: false,
        footnote_start: 1,
    };
    let Rendered { html, footnotes } = html::render(&Node::new(Kind::Doc, content).write(), &options);
    let html = html + &html::render_footnotes(&footnotes, 1);
    let name = fresh_name();
    let piece = escaped(&slice.write().to_string());
    let piece = if piece.len() + html.len() < LONGEST { format!(" data-piece=\"{piece}\"") } else { String::new() };
    let html = format!("<div data-huangnotes=\"{name}\"{piece}>{html}</div>");
    Some(Copied { text, html, name, slice })
}

/// What a tag of ours says of itself.
fn attribute<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let start = html.find(&format!(" {name}=\""))? + name.len() + 3;
    html[start..].split('"').next()
}

/// Whether it is the piece that was copied under this name.
pub fn is_named(html: &str, name: &str) -> bool {
    attribute(html, "data-huangnotes") == Some(name)
}

/// Whether a piece from outside is one that can be: its nodes hold what they may hold, but
/// those that were cut through need not be complete.
fn holds(content: &Fragment, open_start: usize, open_end: usize) -> bool {
    let last = content.len().saturating_sub(1);
    content.iter().enumerate().all(|(i, node)| {
        let start = if i == 0 { open_start } else { 0 };
        let end = if i == last { open_end } else { 0 };
        if start + end == 0 {
            return node.is_valid();
        }
        let fits = Match::of(node.kind()).fill(node.content(), false, 0).is_some();
        fits && holds(node.content(), start.saturating_sub(1), end.saturating_sub(1))
    })
}

/// A piece that was copied from a text of HuangNotes, here or in another window.
fn own(html: &str) -> Option<Slice> {
    let name = attribute(html, "data-huangnotes")?;
    let last =
        LAST.with_borrow(|last| last.iter().flatten().find(|(own, _)| own == name).map(|(_, slice)| slice.clone()));
    last.or_else(|| {
        let piece: Value = serde_json::from_str(&unescaped(attribute(html, "data-piece")?)).ok()?;
        Slice::read(&piece).ok().filter(|slice| holds(&slice.content, slice.open_start, slice.open_end))
    })
}

/// Names the pictures of a document that comes from elsewhere, and leaves out those that
/// can't be had.
fn name_pictures(node: &mut Value, media: &[(String, Option<String>)]) {
    if let Some(key) = node.pointer("/attrs/file").and_then(Value::as_str).and_then(|file| file.strip_prefix("import:"))
    {
        let name = media.iter().find(|(known, _)| known == key).and_then(|(_, name)| name.clone());
        node["attrs"]["file"] = name.unwrap_or_default().into();
    }
    if let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) {
        content.iter_mut().for_each(|child| name_pictures(child, media));
        content.retain(|child| child["type"] != "figure" || child["attrs"]["file"] != "");
    }
}

/// A document made of something from elsewhere, as a piece that joins the text around it.
fn piece((mut doc, media): (Value, Vec<ImportedMedia>)) -> Option<Found> {
    let mut pictures = Vec::new();
    let mut names = Vec::new();
    for picture in media {
        let name = match &picture.source {
            ImportedSource::Url(address) if address.starts_with("http") => format!("{FETCH}{address}"),
            ImportedSource::Bytes(_) => format!("{FETCH}{}/{}", fresh_name(), pictures.len()),
            ImportedSource::Url(_) => {
                names.push((picture.key, None));
                continue;
            }
        };
        names.push((picture.key, Some(name.clone())));
        pictures.push((name, picture.source));
    }
    name_pictures(&mut doc, &names);
    let doc = Node::read(&doc).ok()?;
    (!doc.is_empty()).then(|| Found { slice: Slice::open(doc.content().clone(), false), pictures, code: false })
}

/// Lines of plain text as paragraphs. Empty lines only divide them.
pub fn lines(text: &str, marks: &Marks) -> Slice {
    let mut all = Vec::new();
    let mut rest = text;
    loop {
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        let line = rest[..end].replace('\0', "");
        let content = if line.is_empty() { Vec::new() } else { vec![Node::text_with(line, marks.clone())] };
        all.push(Node::new(Kind::Paragraph, content));
        if end == rest.len() {
            break;
        }
        rest = rest[end..].trim_start_matches(['\r', '\n']);
    }
    Slice::open(all.into(), false)
}

/// Whether plain text was meant to be more than that.
pub fn looks_like_markdown(text: &str) -> bool {
    text.lines().any(|line| begins_block(line) || has_strong_or_link(line))
}

/// Something with a space behind it and then a letter.
fn follows(rest: &str) -> bool {
    let mut letters = rest.chars();
    letters.next() == Some(' ') && letters.next().is_some_and(|c| !c.is_whitespace())
}

fn begins_block(line: &str) -> bool {
    let signs = line.len() - line.trim_start_matches('#').len();
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    ((1..=4).contains(&signs) && follows(&line[signs..]))
        || (line.starts_with(['-', '*', '+', '>']) && follows(&line[1..]))
        || (digits > 0 && line[digits..].starts_with(['.', ')']) && follows(&line[digits + 1..]))
        || line.starts_with("```")
        || line == "***"
        || (line.starts_with("![") && line.contains("]("))
}

fn has_strong_or_link(line: &str) -> bool {
    let starts = |at: usize| line[..at].chars().next_back().is_none_or(char::is_whitespace);
    let strong = line.match_indices("**").any(|(at, _)| {
        let inner = &line[at + 2..];
        let end = inner.match_indices("**").find(|(end, _)| *end > 0 && !inner[..*end].ends_with(char::is_whitespace));
        starts(at) && end.is_some() && !inner.starts_with(char::is_whitespace)
    });
    let link = line.match_indices('[').any(|(at, _)| {
        let end = line[at..].find("](http").map(|end| at + end);
        starts(at) && end.is_some_and(|end| end > at + 1 && !line[at..end].contains(']'))
    });
    strong || link
}

/// Whether it was copied from a program for writing code, such as Visual Studio Code. Those
/// put everything into one box with letters of the same width.
fn is_code(html: &str) -> bool {
    let start = html.find("<div").or_else(|| html.find("<pre")).unwrap_or(html.len());
    let outside = html[..start].split('<').all(|tag| {
        tag.is_empty() || !tag.contains('>') || tag.split('>').nth(1).is_none_or(|text| text.trim().is_empty())
    });
    let box_style = html[start..].split('>').next().unwrap_or_default();
    outside && box_style.contains("monospace") && box_style.contains("white-space: pre")
}

/// The names under which the browser engine in Visual Studio Code gives the system what has no
/// name of its own there: on Windows, on macOS and elsewhere.
pub const WEB_DATA: [&str; 3] =
    ["Chromium Web Custom MIME Data Format", "org.chromium.web-custom-data", "chromium/x-web-custom-data"];

/// The language of code that Visual Studio Code has copied, out of [`WEB_DATA`]: a list of
/// names and values, each with its length before it.
pub fn language(data: &[u8]) -> Option<String> {
    let number = |at: usize| Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize);
    let mut at = 8;
    let mut word = || {
        let (start, size) = (at + 4, number(at)?.checked_mul(2)?);
        let (units, _) = data.get(start..start.checked_add(size)?)?.as_chunks();
        at = start + size.next_multiple_of(4);
        Some(String::from_utf16_lossy(&units.iter().map(|unit| u16::from_le_bytes(*unit)).collect::<Vec<_>>()))
    };
    for _ in 0..number(4)? {
        let (name, value) = (word()?, word()?);
        if name == "vscode-editor-data" {
            let value: Value = serde_json::from_str(&value).ok()?;
            return value["mode"].as_str().filter(|mode| !mode.is_empty()).map(str::to_owned);
        }
    }
    None
}

/// What there is to put in at some place. With `plain`, only its words.
pub fn read(state: &State, at: usize, text: &str, html: Option<&str>, plain: bool) -> Option<(Found, bool)> {
    let html = html.filter(|html| !plain && !html.trim().is_empty());
    let at = state.doc().resolve(at);
    let found = |slice: Slice| Found { slice, ..Found::default() };
    let lines_of = |text: &str| text.replace("\r\n", "\n").replace(['\r', '\0'], "");
    if at.parent().kind() == Kind::CodeBlock {
        let code = lines_of(text);
        return (!code.is_empty()).then(|| (found(Slice::closed(Node::words(&code))), false));
    }
    if let Some(slice) = html.and_then(own) {
        return Some((found(slice), false));
    }
    if html.is_some_and(is_code) && !text.is_empty() {
        let code = Node::new(Kind::CodeBlock, Node::words(&lines_of(text)));
        return Some((Found { code: true, ..found(Slice::closed(code)) }, false));
    }
    let better = match html {
        Some(html) => piece(html::parse(html)),
        None if !plain && looks_like_markdown(text) => piece(markdown::parse(text)),
        None => None,
    };
    if let Some(found) = better {
        return Some((found, true));
    }
    let marks = state.stored().cloned().unwrap_or_else(|| at.marks());
    (!text.is_empty()).then(|| (found(lines(text, &marks)), !plain))
}

/// Puts a piece in place of what is selected. An address makes a link of selected words.
/// In a piece from elsewhere, the signs of Markdown and addresses are seen as well.
pub fn paste(e: &mut Edit, slice: &Slice, foreign: bool) -> bool {
    let selection = e.selection();
    if matches!(selection, Selection::Text { .. }) && !selection.is_empty(&e.doc) {
        let words: String = slice.content.iter().map(Node::all_text).collect();
        if typing::is_address(&words) && !is_in(&e.doc, &selection, Some(Kind::CodeBlock), &Value::Null) {
            return set_link(e, &words);
        }
    }
    let cells = matches!(selection, Selection::Cells { .. });
    let since = e.steps.len();
    e.begin().paste(slice);
    if foreign
        && !cells
        && let Some((from, to)) = e.touched(since)
    {
        mark_signs(e, from, to);
    }
    true
}

const SIGNS: [(&str, MarkKind); 8] = [
    ("==", MarkKind::Highlight),
    ("~~", MarkKind::Strike),
    ("*", MarkKind::Italic),
    ("_", MarkKind::Italic),
    ("**", MarkKind::Bold),
    ("__", MarkKind::Bold),
    ("`", MarkKind::Code),
    ("", MarkKind::Link),
];

/// Words between two of the same signs, after a space or at the beginning of a line.
fn between(text: &str, sign: &str, out: &mut Vec<(usize, usize)>) {
    let letter = sign.chars().next().unwrap_or_default();
    let mut at = 0;
    while let Some(start) = text[at..].find(sign).map(|start| at + start) {
        let inner = start + sign.len();
        at = inner;
        let begins = text[..start].chars().next_back().is_none_or(char::is_whitespace);
        let Some(end) = text[inner..].find(letter).map(|end| inner + end) else { return };
        if begins
            && !text[inner..end].trim().is_empty()
            && text[end..].starts_with(sign)
            && !text[end + sign.len()..].starts_with(letter)
        {
            out.push((start, end + sign.len()));
            at = end + sign.len();
        }
    }
}

fn addresses(text: &str, out: &mut Vec<(usize, usize)>) {
    let mut at = 0;
    for word in text.split(|c: char| typing::divides(c) || c == '\u{1}') {
        let start = at + text[at..].find(word).unwrap_or(0);
        at = start + word.len();
        let inner = word.trim_start_matches(['(', '[', '<', '"', '\'']);
        let start = start + word.len() - inner.len();
        let mut link = inner;
        while !link.is_empty() && !typing::is_address(link) {
            link = &link[..link.len() - link.chars().next_back().map_or(1, char::len_utf8)];
            if !inner[link.len()..].chars().all(|c| c.is_ascii_punctuation() || "”’»…".contains(c)) {
                link = "";
            }
        }
        if !link.is_empty() {
            out.push((start, start + link.len()));
        }
    }
}

/// Marks what stands between signs, and makes links of addresses.
fn mark_signs(e: &mut Edit, from: usize, to: usize) {
    let doc = e.doc.clone();
    let mut found: Vec<(usize, usize, &str, MarkKind)> = Vec::new();
    doc.between(from, to, &mut |node, pos, _| {
        if !node.kind().is_textblock() {
            return true;
        }
        let start = from.saturating_sub(pos + 1);
        let end = (to - (pos + 1).min(to)).min(node.content().size());
        if node.kind() != Kind::CodeBlock && start < end {
            // Everything that isn't text takes one place, here as in the document.
            let text = node.text_between(start, end, "", &|leaf| {
                if leaf.kind() == Kind::HardBreak { "\n" } else { "\u{1}" }.into()
            });
            for (sign, kind) in SIGNS {
                let mut places = Vec::new();
                if sign.is_empty() {
                    addresses(&text, &mut places)
                } else {
                    between(&text, sign, &mut places)
                }
                let at = pos + 1 + start;
                found.extend(places.into_iter().map(|(from, to)| (at + from, at + to, sign, kind)));
            }
        }
        false
    });
    found.sort_by_key(|(from, ..)| std::cmp::Reverse(*from));
    let mut last = usize::MAX;
    for (from, to, sign, kind) in found {
        if to > last {
            continue;
        }
        last = from;
        if kind == MarkKind::Link {
            let address = e.doc.text_between(from, to, "", &|_| String::new());
            typing::link_between(e, from, to, &address);
        } else {
            typing::mark_between(e, kind, (from, to), (from + sign.len(), to - sign.len()));
        }
    }
}

/// Puts a piece where it was let go, and selects it there. Says whether it fits.
pub fn put(e: &mut Edit, at: usize, slice: &Slice, foreign: bool) -> bool {
    let since = e.steps.len();
    let only = slice.content.first().filter(|_| slice.content.len() == 1 && slice.open_start + slice.open_end == 0);
    match only {
        Some(node) => e.replace_range_with(at, at, node.clone()),
        None => e.replace_range(at, at, slice),
    }
    if e.steps.len() == since {
        return false;
    }
    let there = e.doc.resolve(at).node_after();
    if only.is_some_and(|node| node.kind().is_selectable() && there.is_some_and(|there| there.same_markup(node))) {
        e.select(Selection::Node(at));
    } else {
        let mut end = e.moved(at, true, since);
        e.mapping.maps()[e.steps.len() - 1].for_each(&mut |_, (_, new)| end = new);
        e.select(Selection::between(&e.doc.clone(), at, end));
    }
    if foreign && let Some((from, to)) = e.touched(since) {
        mark_signs(e, from, to);
    }
    true
}

/// Where a piece can go that is let go at some place: there, or at the nearer edge of what is
/// around that place.
pub fn drop_point(doc: &Node, pos: usize, slice: &Slice) -> usize {
    let at = doc.resolve(pos);
    let mut content = slice.content.clone();
    for _ in 0..slice.open_start {
        content = content.first().map(|node| node.content().clone()).unwrap_or_default();
    }
    let Some(first) = content.first().map(Node::kind) else { return pos };
    for wrapped in [false, true] {
        if wrapped && slice.open_start > 0 {
            break;
        }
        for d in (0..=at.depth()).rev() {
            let own = d == at.depth();
            let after = !own && pos > usize::midpoint(at.start(d + 1), at.end(d + 1));
            let (parent, index) = (at.node(d), at.index(d) + usize::from(after));
            let fits = if wrapped {
                let around = parent.match_at(index).wrapping(first).and_then(|around| around.first().copied());
                around.is_some_and(|kind| parent.can_replace_with(index, index, kind))
            } else {
                parent.can_replace_all(index, index, &content)
            };
            if fits {
                return match (own, after) {
                    (true, _) => pos,
                    (_, true) => at.after(d + 1),
                    _ => at.before(d + 1),
                };
            }
        }
    }
    pos
}

/// A figure for a stored file. Nothing for what a text can't show.
pub fn figure(file: &FileInfo) -> Option<Node> {
    let media = file.mime.split('/').next().filter(|kind| ["image", "video", "audio"].contains(kind))?;
    let attrs = json!({ "file": file.hash, "media": media, "width": file.width, "height": file.height });
    Some(Node::with(Kind::Figure, &attrs, Fragment::default()))
}
