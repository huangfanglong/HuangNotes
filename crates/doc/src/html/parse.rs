//! HTML to blocks.

use std::collections::{HashMap, HashSet};
use std::mem::take;

use serde_json::{Value, json};

use super::css::{Declared, align, property};
use super::dom::{Dom, Id};
use super::notes::{Notes, Page};
use super::url;
use crate::inline::{Line, Look, Marker, Marks, Script};
use crate::outline::media::{Media, Show};
use crate::outline::{self, ListItem, ListKind, MAX_NESTING};
use crate::text::{block_text, is_cjk, plain};
use crate::{ImportedSource, attr, children, is_textblock, kind, node, plain_import};

/// Elements deeper than this give up only their text.
const MAX_DEPTH: usize = 150;

/// What an element inherits from those around it.
#[derive(Clone, Default)]
struct Context {
    marks: Marks,
    align: Option<&'static str>,
    heading: Option<i64>,
    /// Line breaks and spaces in the source count.
    pre: bool,
    depth: usize,
    /// How many quotes, lists, tables and figures are around.
    nesting: usize,
}

impl Context {
    fn nested(&self) -> Self {
        Self { nesting: self.nesting + 1, heading: None, ..self.clone() }
    }

    fn inside(&self, name: &str, heading: Option<i64>, declared: &Declared) -> Self {
        let mut cx = self.clone();
        cx.depth += 1;
        cx.align = declared.align.or(cx.align);
        cx.pre = declared.pre.unwrap_or(cx.pre);
        if heading.is_some() {
            // How a heading looks is for the style of the book to say.
            cx.heading = heading;
            cx.marks.bold = false;
            return cx;
        }
        let mut look = usual_look(name);
        look.cover(&declared.look);
        let marks = &mut cx.marks;
        marks.bold = look.bold.unwrap_or(marks.bold) && cx.heading.is_none();
        marks.italic = look.italic.unwrap_or(marks.italic);
        marks.code |= look.code == Some(true);
        // A line drawn by an outer element stays, whatever an inner one says.
        // That links are underlined goes without saying.
        let of_link = name == "a" || marks.link.is_some() && name != "u";
        marks.underline |= look.underline == Some(true) && !of_link;
        marks.strike |= look.strike == Some(true);
        if let Some(script @ (Script::Sub | Script::Super)) = look.script {
            marks.script = Some(script);
        }
        if let Some(Some(marker)) = look.highlight {
            marks.highlight = Some(marker);
        }
        cx
    }
}

fn usual_look(name: &str) -> Look {
    let mut look = Look::default();
    match name {
        "b" | "strong" => look.bold = Some(true),
        "i" | "em" | "cite" | "dfn" | "var" => look.italic = Some(true),
        "u" | "ins" => look.underline = Some(true),
        "s" | "strike" | "del" => look.strike = Some(true),
        "code" | "tt" | "kbd" | "samp" => look.code = Some(true),
        "sub" => look.script = Some(Script::Sub),
        "sup" => look.script = Some(Script::Super),
        "mark" => look.highlight = Some(Some(Marker::default())),
        _ => {}
    }
    look
}

/// White space that waits for the next word.
#[derive(Default)]
struct Gap {
    /// Spaces to write. A run of ordinary white space counts as one.
    width: usize,
    soft: bool,
    hard: bool,
    newline: bool,
    marks: Marks,
}

impl Gap {
    fn add(&mut self, c: char, cx: &Context) {
        if self.width == 0 {
            self.marks = cx.marks.clone();
        }
        let soft = c != '\u{a0}' && !cx.pre;
        self.width += usize::from(!(soft && self.soft));
        self.soft = soft;
        self.hard |= c == '\u{a0}';
        self.newline |= c == '\n';
    }

    fn text(&self, before: Option<char>, after: Option<char>) -> String {
        match self.width {
            1 if self.hard => "\u{a0}".into(),
            1 if self.newline && joins(before, after) => String::new(),
            // Editors write two spaces as a hard and a soft one.
            width => " ".repeat(width.min(80)),
        }
    }
}

/// Whether a line break in the source between two characters is not a space:
/// Chinese and Japanese are written without any.
pub(crate) fn joins(before: Option<char>, after: Option<char>) -> bool {
    let wide = |c: char| is_cjk(c) || matches!(c as u32, 0x3000..=0x303F | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF);
    let shared = |c: char| "“”‘’—…·".contains(c);
    match (before, after) {
        (Some(a), Some(b)) => wide(a) && (wide(b) || shared(b)) || shared(a) && wide(b),
        _ => false,
    }
}

/// Text with its white space as a browser shows it.
pub(crate) fn collapse(text: &str) -> String {
    let mut flow = Flow::default();
    flow.text(text, &Context::default());
    block_text(&node("paragraph", None, flow.line.take()))
}

/// A run of blocks being filled: the document, a quote, a cell, a list item.
#[derive(Default)]
struct Flow {
    blocks: Vec<Value>,
    /// List paragraphs of a word processor, waiting for the end of their list.
    items: Vec<ListItem>,
    line: Line,
    heading: Option<i64>,
    align: Option<&'static str>,
    gap: Gap,
    breaks: usize,
    /// The last character of the line, and how many there are since a break.
    last: Option<char>,
    run: usize,
    /// Pictures in a heading. They go below it.
    below: Vec<Value>,
}

impl Flow {
    fn text(&mut self, text: &str, cx: &Context) {
        let is_gap = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c' | '\u{a0}');
        let mut rest = text;
        while !rest.is_empty() {
            let (word, after) = rest.split_at(rest.find(is_gap).unwrap_or(rest.len()));
            if !word.is_empty() {
                self.word(word, cx);
            }
            let end = after.find(|c| !is_gap(c)).unwrap_or(after.len());
            for c in after[..end].chars() {
                if cx.pre && c == '\n' {
                    self.line_break();
                } else {
                    self.gap.add(c, cx);
                }
            }
            rest = &after[end..];
        }
    }

    fn word(&mut self, word: &str, cx: &Context) {
        self.settle(word, cx);
        self.line.text(word, &cx.marks);
        self.last = word.chars().next_back();
        self.run += word.chars().count();
    }

    /// Writes the line breaks and the white space that come before a word.
    fn settle(&mut self, word: &str, cx: &Context) {
        let (gap, breaks) = (take(&mut self.gap), take(&mut self.breaks));
        let title = cx.heading.is_some();
        if self.line.is_empty() {
            if breaks > 0 && !title {
                self.blank();
            }
        } else if breaks > 1 && !title || breaks == 1 && self.starts_paragraph(&gap, word) {
            self.end_block();
            if breaks > 2 {
                self.blank();
            }
        } else if breaks > 0 {
            self.line.hard_break();
            (self.last, self.run) = (None, 0);
            if gap.hard {
                self.line.text(&" ".repeat(gap.width.min(80)), &gap.marks);
            }
        } else {
            self.line.text(&gap.text(self.last, word.chars().next()), &gap.marks);
        }
        if self.line.is_empty() {
            (self.heading, self.align) = (cx.heading, cx.align);
        }
    }

    /// Old web pages separate paragraphs by one line break and an indent. In
    /// verse the lines are short.
    fn starts_paragraph(&self, gap: &Gap, word: &str) -> bool {
        self.heading.is_none() && (word.starts_with("\u{3000}\u{3000}") || gap.hard && gap.width > 1 && self.run > 60)
    }

    fn line_break(&mut self) {
        self.gap = Gap::default();
        self.breaks += 1;
    }

    fn footnote(&mut self, text: &str, cx: &Context) {
        // A line break in the source is a space here if it is one between words
        // of this script.
        let before = self.last.map(String::from).unwrap_or_default();
        self.settle(&before, cx);
        self.line.footnote(text);
    }

    fn end_block(&mut self) {
        // `<p><br></p>` and `<p>&nbsp;</p>` are how editors write a blank line.
        let blank = self.breaks > 0 || self.gap.hard;
        (self.gap, self.breaks, self.last, self.run) = (Gap::default(), 0, None, 0);
        let content = self.line.take();
        if !content.is_empty() {
            let block = match self.heading {
                Some(level) => outline::heading(level, content),
                None => paragraph(content, self.align),
            };
            self.push(block);
        } else if blank {
            self.blank();
        }
        for figure in take(&mut self.below) {
            self.push(figure);
        }
    }

    fn blank(&mut self) {
        if !self.blocks.last().is_some_and(outline::is_blank) {
            self.push(paragraph(Vec::new(), None));
        }
    }

    fn push(&mut self, block: Value) {
        self.end_list();
        self.blocks.push(block);
    }

    fn end_list(&mut self) {
        self.blocks.extend(outline::lists(take(&mut self.items)));
    }

    fn finish(mut self) -> Vec<Value> {
        self.end_block();
        self.end_list();
        self.blocks
    }
}

fn paragraph(content: Vec<Value>, align: Option<&str>) -> Value {
    let align = align.filter(|&align| align != "left" && !content.is_empty());
    node("paragraph", align.map(|align| json!({ "textAlign": align })), content)
}

/// Loads a file of the book that a page belongs to.
pub(crate) type Load<'a> = &'a mut dyn FnMut(&str) -> Option<Vec<u8>>;

pub(crate) struct Reader<'a> {
    page: &'a Page,
    notes: &'a Notes,
    media: &'a mut Media,
    /// `None` for a web page, whose files are somewhere else.
    load: Option<Load<'a>>,
    base: Option<String>,
    /// The number of the block that an element with an id is in or starts.
    pub anchors: HashMap<String, usize>,
    here: usize,
    /// References to footnotes that are in the text.
    shown: HashSet<Id>,
}

impl<'a> Reader<'a> {
    pub fn new(page: &'a Page, notes: &'a Notes, media: &'a mut Media, load: Option<Load<'a>>) -> Self {
        let dom = &page.dom;
        let base = dom.find(Dom::ROOT, "base").and_then(|id| dom.attr(id, "href"));
        let base = base.filter(|base| base.starts_with("http")).map(str::to_owned);
        Self { page, notes, media, load, base, anchors: HashMap::new(), here: 0, shown: HashSet::new() }
    }

    /// The blocks inside an element.
    pub fn blocks(&mut self, id: Id) -> Vec<Value> {
        let mut flow = Flow::default();
        self.children(id, &Context::default(), &mut flow);
        let mut blocks = flow.finish();
        blocks.extend(self.stray_notes(id));
        blocks
    }

    /// Notes whose references are in a part that is not shown, or in another
    /// note. Their words must not go missing with them.
    fn stray_notes(&self, id: Id) -> Vec<Value> {
        let references = &self.notes.references;
        let shown: HashSet<&String> = self.shown.iter().filter_map(|id| references.get(id)).collect();
        let mut stray: Vec<&String> = Vec::new();
        for text in self.page.dom.descendants(id).filter_map(|id| references.get(&id)) {
            if !shown.contains(text) && !stray.contains(&text) {
                stray.push(text);
            }
        }
        let line = |line: &str| paragraph(vec![json!({ "type": "text", "text": line })], None);
        stray.into_iter().flat_map(|text| text.lines()).map(line).collect()
    }

    fn children(&mut self, id: Id, cx: &Context, flow: &mut Flow) {
        for &child in self.page.dom.children(id) {
            self.node(child, cx, flow);
        }
    }

    fn node(&mut self, id: Id, cx: &Context, flow: &mut Flow) {
        let dom = &self.page.dom;
        if let Some(text) = self.notes.references.get(&id) {
            self.shown.insert(id);
            // The element can hold a space beside the number.
            let content = dom.content(id);
            let is_space = |c: Option<char>| c.is_some_and(char::is_whitespace);
            flow.text(if is_space(content.chars().next()) { " " } else { "" }, cx);
            flow.footnote(text, cx);
            return flow.text(if is_space(content.chars().next_back()) { " " } else { "" }, cx);
        }
        if self.notes.consumed.contains(&id) {
            return;
        }
        if let Some(text) = dom.text(id) {
            return flow.text(text, cx);
        }
        let name = dom.name(id);
        if name.is_empty() || is_skipped(dom, id, cx) {
            return;
        }
        if cx.depth == MAX_DEPTH {
            return flow.text(&dom.content(id), cx);
        }
        if cx.nesting == 0 {
            self.here = flow.blocks.len() + usize::from(!flow.items.is_empty());
        }
        for anchor in [dom.attr(id, "id"), dom.attr(id, "name")].into_iter().flatten() {
            self.anchors.entry(anchor.to_owned()).or_insert(self.here);
        }
        let mut declared = self.page.sheet.style(dom, id);
        // With a date these are changes that somebody tracked.
        let tracked = dom.attr(id, "datetime").is_some();
        if declared.hidden || tracked && name == "del" {
            return;
        }
        if tracked && name == "ins" || dom.has_class(id, |class| class == "msoIns") {
            declared.look.underline = Some(false);
        }
        // How the editor and the exports name their markers.
        if let Some(marker) = dom.attr(id, "data-color").and_then(Marker::numbered)
            && (name == "mark" || declared.look.highlight.is_some())
        {
            declared.look.highlight = Some(Some(marker));
        }
        let side = dom.attr(id, "align").and_then(align);
        declared.align = declared.align.or(if name == "center" { Some("center") } else { side });
        let mut inner = cx.inside(name, heading_level(dom, id), &declared);
        if let Some(href) = dom.attr(id, "href").filter(|_| name == "a") {
            inner.marks.link = url::link(href, self.base.as_deref()).or(inner.marks.link);
        }
        self.element(id, &declared, &inner, flow);
    }

    fn element(&mut self, id: Id, declared: &Declared, cx: &Context, flow: &mut Flow) {
        let dom = &self.page.dom;
        match dom.name(id) {
            "br" if is_page_break(dom, id) => {}
            "br" => flow.line_break(),
            "hr" => {
                flow.end_block();
                flow.push(outline::scene_break());
            }
            "img" | "image" => self.picture(id, declared, cx, flow),
            "video" => self.player(id, "video", cx, flow),
            "audio" => self.player(id, "audio", cx, flow),
            "svg" => {
                for inner in dom.descendants(id).filter(|&inner| dom.name(inner) == "image") {
                    self.picture(inner, declared, cx, flow);
                }
            }
            "noscript" => self.fallback(id, declared, cx, flow),
            "figure" => self.figure(id, cx, flow),
            "ruby" => self.ruby(id, cx, flow),
            "q" => {
                flow.word("“", cx);
                self.children(id, cx, flow);
                flow.word("”", cx);
            }
            "pre" | "listing" | "xmp" => self.preformatted(id, cx, flow),
            "ul" | "ol" | "menu" | "dir" if cx.nesting < MAX_NESTING => self.list(id, cx, flow),
            "table" => self.table(id, cx, flow),
            "blockquote" if cx.nesting < MAX_NESTING => {
                flow.end_block();
                let mut inner = Flow::default();
                self.children(id, &cx.nested(), &mut inner);
                let blocks = inner.finish();
                if !blocks.is_empty() {
                    flow.push(node("blockquote", None, blocks));
                }
            }
            _ if heading_level(dom, id).is_some() => self.heading(id, cx, flow),
            name if is_block(name) => self.block(id, cx, flow),
            _ => self.children(id, cx, flow),
        }
    }

    fn block(&mut self, id: Id, cx: &Context, flow: &mut Flow) {
        let dom = &self.page.dom;
        if cx.heading.is_some() {
            // The lines of one title.
            flow.breaks = flow.breaks.max(usize::from(!flow.line.is_empty()));
            self.children(id, cx, flow);
            flow.breaks = flow.breaks.max(usize::from(!flow.line.is_empty()));
            return;
        }
        flow.end_block();
        if is_scene_break(dom, id) {
            return flow.push(outline::scene_break());
        }
        if is_caption(dom, id) && self.caption(id, cx, flow) {
            return;
        }
        if let Some((level, kind)) = word_list(dom, id) {
            let mut inner = Flow::default();
            self.children(id, &cx.nested(), &mut inner);
            return flow.items.push(ListItem { level, kind, content: inner.finish() });
        }
        self.children(id, cx, flow);
        flow.end_block();
    }

    fn heading(&mut self, id: Id, cx: &Context, flow: &mut Flow) {
        flow.end_block();
        self.children(id, cx, flow);
        if flow.line.is_empty() {
            (flow.breaks, flow.gap) = (0, Gap::default());
            // A title that is a picture has its words in the description.
            let alt = flow.below.iter().find_map(|figure| attr(figure, "alt").as_str());
            if let Some(alt) = alt.map(str::to_owned) {
                flow.text(&alt, cx);
            }
        }
        flow.end_block();
    }

    /// Gives the text of an element to the figure before it.
    fn caption(&mut self, id: Id, cx: &Context, flow: &mut Flow) -> bool {
        let bare = |block: &Value| kind(block) == "figure" && children(block).is_empty();
        if !flow.blocks.last().is_some_and(bare) {
            return false;
        }
        let content = self.inline(id, cx);
        if let Some(figure) = flow.blocks.last_mut()
            && !content.is_empty()
        {
            figure["content"] = content.into();
        }
        true
    }

    /// The content of an element as one line.
    fn inline(&mut self, id: Id, cx: &Context) -> Vec<Value> {
        let mut flow = Flow::default();
        self.children(id, &cx.nested(), &mut flow);
        let mut out = Vec::new();
        for block in flow.finish() {
            let content = match is_textblock(&block) {
                true => children(&block).to_vec(),
                false => vec![json!({ "type": "text", "text": plain(&block) })],
            };
            if !out.is_empty() && !content.is_empty() {
                out.push(json!({ "type": "hardBreak" }));
            }
            out.extend(content.into_iter().filter(|node| node["text"] != ""));
        }
        out
    }

    fn figure(&mut self, id: Id, cx: &Context, flow: &mut Flow) {
        flow.end_block();
        let dom = &self.page.dom;
        let mut inner = Flow::default();
        let is_caption = |&child: &Id| dom.name(child) == "figcaption";
        let (captions, content): (Vec<Id>, Vec<Id>) = dom.children(id).iter().partition(|c| is_caption(c));
        for child in content.into_iter().chain(captions) {
            self.node(child, &cx.nested(), &mut inner);
            inner.end_block();
        }
        let (size, float) = shape(dom, id);
        for mut block in inner.finish() {
            if kind(&block) == "figure" {
                if let Some(size) = size {
                    block["attrs"]["size"] = size.into();
                }
                if let Some(float) = float {
                    block["attrs"]["float"] = float.into();
                }
            }
            flow.push(block);
        }
    }

    fn picture(&mut self, id: Id, declared: &Declared, cx: &Context, flow: &mut Flow) {
        let dom = &self.page.dom;
        let alt = dom.attr(id, "alt").unwrap_or("").trim();
        if is_character(dom, id, alt) {
            return flow.text(alt, cx);
        }
        let is_dot = |side: &str| {
            let length = dom.attr(id, side).map(|value| value.trim_end_matches("px").parse::<f32>());
            matches!(length, Some(Ok(length)) if length <= 2.0)
        };
        if is_dot("width") && is_dot("height") {
            return;
        }
        let Some(index) = self.addresses(id).iter().find_map(|address| self.file(address)) else {
            return;
        };
        let (size, float) = shape(dom, id);
        let side = dom.attr(id, "align").and_then(align).filter(|side| matches!(*side, "left" | "right"));
        let float = float.or(declared.float).or(side).unwrap_or("none");
        let size = size.unwrap_or(if float == "none" { "column" } else { "small" });
        let figure = self.media.figure(index, &Show { alt, size, float, ..Show::default() }, Vec::new());
        if cx.heading.is_some() {
            flow.below.push(figure);
        } else if float != "none" && !flow.line.is_empty() {
            // Text flows around it, so it need not cut the paragraph in two.
            flow.push(figure);
        } else {
            flow.end_block();
            flow.push(figure);
        }
    }

    /// Where a picture may be, the best address first.
    fn addresses(&self, id: Id) -> Vec<String> {
        let dom = &self.page.dom;
        let get = |name: &str| dom.attr(id, name).filter(|value| !value.trim().is_empty());
        let late = ["data-src", "data-lazy-src", "data-original", "data-lazy"].into_iter().filter_map(get);
        let sets = ["srcset", "data-srcset"].into_iter().filter_map(get);
        let largest = sets.filter_map(|set| set.split(", ").last()?.split_whitespace().next());
        let own = get("src").or_else(|| get("href"));
        // Pages that load pictures late put an empty one there first.
        let stand_in = own.is_some_and(|src| src.starts_with("data:"));
        let mut out: Vec<&str> = own.into_iter().chain(late).chain(largest).collect();
        if stand_in {
            out.rotate_left(1);
        }
        out.into_iter().map(str::to_owned).collect()
    }

    /// Registers the file at an address.
    fn file(&mut self, address: &str) -> Option<usize> {
        let address = url::media(address, self.base.as_deref())?;
        if address.get(..5).is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:")) {
            return self.media.add(&address, || {
                let (mime, bytes) = url::data(&address)?;
                Some((ImportedSource::Bytes(bytes), Some(mime), String::new()))
            });
        }
        if let Some(load) = &mut self.load
            && !address.contains("://")
        {
            let path = address.split(['?', '#']).next().unwrap_or("");
            let path = url::join(&self.page.path, &url::decode(path));
            return self.media.add(&path, || Some((ImportedSource::Bytes(load(&path)?), None, url::file_name(&path))));
        }
        let name = url::file_name(&address);
        self.media.add(&address, || Some((ImportedSource::Url(address.clone()), None, name)))
    }

    /// Pictures for browsers without scripts, unless the same one came just before.
    fn fallback(&mut self, id: Id, declared: &Declared, cx: &Context, flow: &mut Flow) {
        let dom = &self.page.dom;
        for inner in dom.descendants(id).filter(|&inner| dom.name(inner) == "img") {
            let found = self.addresses(inner).iter().find_map(|address| self.file(address));
            let key = found.map(|index| format!("import:{}", self.media.found[index].key));
            let shown = |block: &Value| attr(block, "file").as_str() == key.as_deref();
            if !flow.blocks.last().is_some_and(shown) {
                self.picture(inner, declared, cx, flow);
            }
        }
    }

    fn player(&mut self, id: Id, media: &'static str, cx: &Context, flow: &mut Flow) {
        let dom = &self.page.dom;
        let sources = dom.descendants(id).filter(|&inner| dom.name(inner) == "source");
        let mut addresses = std::iter::once(id).chain(sources).filter_map(|id| dom.attr(id, "src"));
        let Some(index) = addresses.find_map(|address| self.file(address)) else { return };
        let on = |name: &str| dom.attr(id, name).is_some();
        let alt = dom.attr(id, "aria-label").or(dom.attr(id, "title")).unwrap_or("");
        let playback = (on("loop"), on("autoplay"), on("muted"));
        let show = Show { media, alt, playback, ..Show::default() };
        let figure = self.media.figure(index, &show, Vec::new());
        if cx.heading.is_some() {
            return flow.below.push(figure);
        }
        flow.end_block();
        flow.push(figure);
    }

    /// Readings go with the characters before them. In the older form a row of
    /// `<rb>` is followed by a row of `<rt>`.
    fn ruby(&mut self, id: Id, cx: &Context, flow: &mut Flow) {
        let dom = &self.page.dom;
        let mut bases: Vec<Vec<Id>> = Vec::new();
        let mut readings: Vec<String> = Vec::new();
        let in_rows = dom.children(id).iter().any(|&child| dom.name(child) == "rb");
        for &child in dom.children(id) {
            let is_space =
                dom.text(child).is_some_and(|text| text.trim().is_empty()) && (in_rows || !readings.is_empty());
            match dom.name(child) {
                "rp" => {}
                "" if is_space => {}
                "rt" => readings.push(collapse(&dom.content(child))),
                "rtc" => {
                    let inner = dom.children(child).iter().filter(|&&id| dom.name(id) == "rt");
                    readings.extend(inner.map(|&rt| collapse(&dom.content(rt))));
                }
                name => {
                    if !readings.is_empty() {
                        self.annotate(take(&mut bases), take(&mut readings), cx, flow);
                    }
                    match bases.last_mut() {
                        Some(base) if name != "rb" => base.push(child),
                        _ => bases.push(vec![child]),
                    }
                }
            }
        }
        self.annotate(bases, readings, cx, flow);
    }

    fn annotate(&mut self, bases: Vec<Vec<Id>>, readings: Vec<String>, cx: &Context, flow: &mut Flow) {
        let pairs = if bases.len() == readings.len() {
            bases.into_iter().zip(readings).collect()
        } else {
            vec![(bases.concat(), readings.concat())]
        };
        for (base, reading) in pairs {
            let mut cx = cx.clone();
            cx.marks.ruby = Some(reading).filter(|reading| !reading.is_empty());
            for id in base {
                self.node(id, &cx, flow);
            }
        }
    }

    fn preformatted(&mut self, id: Id, cx: &Context, flow: &mut Flow) {
        let dom = &self.page.dom;
        flow.end_block();
        if dom.has_class(id, |c| c.contains("verse") || c.contains("poe")) {
            self.children(id, &Context { pre: true, ..cx.clone() }, flow);
            return flow.end_block();
        }
        let mut text = String::new();
        for inner in dom.descendants(id) {
            match dom.name(inner) {
                "br" => text.push('\n'),
                _ => text.push_str(dom.text(inner).unwrap_or("")),
            }
        }
        let code = dom.find(id, "code");
        let classes = [Some(id), code].into_iter().flatten().filter_map(|id| dom.attr(id, "class"));
        let language = classes
            .flat_map(str::split_ascii_whitespace)
            .find_map(|class| class.strip_prefix("language-").or_else(|| class.strip_prefix("lang-")));
        // Browsers show plain text files like this.
        if code.is_none() && language.is_none() && text.len() > 3000 {
            for block in plain_import::blocks(&text) {
                flow.push(block);
            }
            return;
        }
        let text = text.trim_end_matches(['\n', '\r', ' ']);
        if !text.trim().is_empty() {
            let content = vec![json!({ "type": "text", "text": text })];
            flow.push(node("codeBlock", Some(json!({ "language": language })), content));
        }
    }

    fn list(&mut self, id: Id, cx: &Context, flow: &mut Flow) {
        flow.end_block();
        let dom = &self.page.dom;
        let ordered = dom.name(id) == "ol";
        let start = dom.attr(id, "start").and_then(|start| start.trim().parse::<u32>().ok());
        let start = u64::from(start.unwrap_or(1));
        let mut items: Vec<ListItem> = Vec::new();
        for &child in dom.children(id) {
            let mut inner = Flow::default();
            let name = dom.name(child);
            let kind = match task(dom, child) {
                _ if ordered => ListKind::Ordered(Some(start + items.len() as u64)),
                Some(checked) => ListKind::Task(checked),
                None => ListKind::Bullet,
            };
            if name == "li" && !self.notes.consumed.contains(&child) {
                self.anchors.extend(dom.attr(child, "id").map(|id| (id.to_owned(), self.here)));
                self.children(child, &cx.nested(), &mut inner);
            } else {
                self.node(child, &cx.nested(), &mut inner);
            }
            let content = inner.finish();
            match items.last_mut() {
                _ if content.is_empty() && name != "li" => {}
                _ if self.notes.consumed.contains(&child) => {}
                // A list inside a list belongs to the entry before it.
                Some(item) if matches!(name, "ul" | "ol" | "menu" | "dir") => {
                    item.content.extend(content);
                }
                _ => items.push(ListItem { level: 0, kind, content }),
            }
        }
        for item in &mut items {
            if let Some(checked) = outline::take_box(&mut item.content)
                && !ordered
            {
                item.kind = ListKind::Task(checked);
            }
        }
        if items.iter().any(|item| matches!(item.kind, ListKind::Task(_))) {
            for item in items.iter_mut().filter(|item| item.kind == ListKind::Bullet) {
                item.kind = ListKind::Task(false);
            }
        }
        if !items.is_empty() {
            flow.push(outline::list(items));
        }
    }

    fn table(&mut self, id: Id, cx: &Context, flow: &mut Flow) {
        flow.end_block();
        let dom = &self.page.dom;
        let is_cell = |&id: &Id| matches!(dom.name(id), "td" | "th");
        let mut rows: Vec<Vec<Id>> = Vec::new();
        for &group in dom.children(id) {
            match dom.name(group) {
                "caption" => {
                    self.children(group, cx, flow);
                    flow.end_block();
                }
                "thead" | "tbody" | "tfoot" => {
                    let inside = dom.children(group).iter().filter(|&&row| dom.name(row) == "tr");
                    let inside = inside.filter(|row| !self.notes.consumed.contains(row));
                    rows.extend(inside.map(|&row| dom.children(row).iter().copied().filter(is_cell).collect()));
                }
                _ => {}
            }
        }
        rows.retain(|row| !row.is_empty());
        let role = dom.attr(id, "role").unwrap_or("");
        let is_layout = matches!(role, "presentation" | "none")
            || rows.iter().map(Vec::len).sum::<usize>() < 2
            || cx.nesting >= MAX_NESTING
            || dom.find(id, "table").is_some();
        if is_layout {
            for cell in rows.concat() {
                self.children(cell, cx, flow);
                flow.end_block();
            }
            return;
        }
        let rows = rows.into_iter().map(|row| {
            let cells = row.into_iter().map(|cell| self.cell(cell, cx)).collect();
            node("tableRow", None, cells)
        });
        let table = node("table", None, rows.collect());
        flow.push(table);
    }

    fn cell(&mut self, id: Id, cx: &Context) -> Value {
        let dom = &self.page.dom;
        let span = |name: &str| {
            let value = dom.attr(id, name).and_then(|value| value.trim().parse::<u32>().ok());
            value.unwrap_or(1).clamp(1, 100)
        };
        let declared = self.page.sheet.style(dom, id);
        let mut cx = cx.nested();
        cx.align = declared.align.or(dom.attr(id, "align").and_then(align)).or(cx.align);
        let mut inner = Flow::default();
        self.children(id, &cx, &mut inner);
        let mut blocks = inner.finish();
        if blocks.is_empty() {
            blocks.push(paragraph(Vec::new(), None));
        }
        let attrs = json!({ "colspan": span("colspan"), "rowspan": span("rowspan"), "colwidth": null });
        let kind = if dom.name(id) == "th" { "tableHeader" } else { "tableCell" };
        node(kind, Some(attrs), blocks)
    }
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "section"
            | "article"
            | "main"
            | "header"
            | "footer"
            | "aside"
            | "address"
            | "details"
            | "summary"
            | "dl"
            | "dt"
            | "dd"
            | "center"
            | "fieldset"
            | "form"
            | "legend"
            | "hgroup"
            | "search"
            | "figcaption"
            | "caption"
            | "li"
            | "body"
            | "ul"
            | "ol"
            | "menu"
            | "dir"
            | "blockquote"
            | "optgroup"
    )
}

fn heading_level(dom: &Dom, id: Id) -> Option<i64> {
    match dom.name(id) {
        "h1" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "h5" => Some(5),
        "h6" => Some(6),
        "p" if dom.has_class(id, |class| class == "MsoTitle") => Some(0),
        _ if dom.attr(id, "role") == Some("heading") => {
            let level = dom.attr(id, "aria-level").and_then(|level| level.trim().parse().ok());
            Some(level.unwrap_or(2).clamp(1, 6))
        }
        _ => None,
    }
}

/// Parts of a page that are not its text.
fn is_skipped(dom: &Dom, id: Id, cx: &Context) -> bool {
    let has = |name: &str, words: &[&str]| {
        dom.attr(id, name).is_some_and(|value| value.split_ascii_whitespace().any(|word| words.contains(&word)))
    };
    let style = |text: &str| dom.attr(id, "style").is_some_and(|style| style.contains(text));
    matches!(
        dom.name(id),
        "script" | "style" | "head" | "title" | "template" | "iframe" | "embed" | "canvas" | "button"
            | "select" | "textarea" | "datalist" | "nav" | "dialog" | "rp" | "input" | "source"
            | "param" | "track" | "wbr" | "colgroup"
    ) || dom.attr(id, "hidden").is_some()
        || has("epub:type", &["pagebreak", "toc", "landmarks", "page-list"])
        || has(
            "role",
            &["navigation", "banner", "contentinfo", "search", "dialog", "doc-toc", "doc-pagebreak"],
        )
        || has(
            "class",
            &[
                "mw-editsection",
                "noprint",
                "sr-only",
                "screen-reader-text",
                "visually-hidden",
                "headerlink",
                "sharedaddy",
                "MsoCommentReference",
                "msocomoff",
                "msocomtxt",
            ],
        )
        || dom.has_class(id, |class| class.starts_with("MsoToc"))
        || dom.name(id) == "a" && dom.attr(id, "aria-hidden") == Some("true")
        || style("mso-element:comment")
        || style("mso-special-character:comment")
        // Bullets that Word draws for programs without lists. A heading keeps
        // its number.
        || cx.heading.is_none() && (style("mso-list:Ignore") || style("mso-list: Ignore"))
}

/// A page break is no line break, though Word writes it as one.
fn is_page_break(dom: &Dom, id: Id) -> bool {
    dom.attr(id, "style").is_some_and(|style| style.contains("page-break"))
}

fn is_scene_break(dom: &Dom, id: Id) -> bool {
    let names = ["scenebreak", "ornamentalbreak", "thoughtbreak", "asterism"];
    dom.has_class(id, |class| {
        let class = class.to_ascii_lowercase().replace(['-', '_'], "");
        names.iter().any(|name| class.contains(name))
    }) && dom.content(id).trim().chars().count() <= 40
}

fn is_caption(dom: &Dom, id: Id) -> bool {
    dom.name(id) == "figcaption" || dom.has_class(id, |class| class.to_ascii_lowercase().contains("caption"))
}

/// Size and side of a figure from the classes that `render` and WordPress use.
fn shape(dom: &Dom, id: Id) -> (Option<&'static str>, Option<&'static str>) {
    let find = |names: &[(&str, &'static str)]| {
        names.iter().find(|(class, _)| dom.has_class(id, |c| c == *class)).map(|(_, name)| *name)
    };
    let size = find(&[
        ("figure-small", "small"),
        ("figure-wide", "wide"),
        ("figure-full", "full"),
        ("alignwide", "wide"),
        ("alignfull", "full"),
    ]);
    let float =
        find(&[("figure-left", "left"), ("figure-right", "right"), ("alignleft", "left"), ("alignright", "right")]);
    (size, float)
}

/// Emoji, drop capitals and rare characters can come as pictures. They belong
/// to the text.
fn is_character(dom: &Dom, id: Id, alt: &str) -> bool {
    if dom.has_class(id, |c| c.contains("emoji") || c.contains("smiley")) {
        return true;
    }
    let mut chars = alt.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return false };
    // What comes right after it on the line.
    let mut at = id;
    let next = loop {
        let Some(parent) = dom.parent(at) else { break None };
        let after = dom.children(parent).iter().skip_while(|&&child| child != at).nth(1);
        if after.is_some() || is_block(dom.name(parent)) {
            break after;
        }
        at = parent;
    };
    let goes_on = next.is_some_and(|&next| {
        let text = dom.text(next).map_or_else(|| dom.content(next), str::to_owned);
        !is_block(dom.name(next)) && text.starts_with(char::is_alphanumeric)
    });
    !c.is_alphanumeric() || goes_on
}

/// Whether a list entry has a box to tick, and whether it is ticked.
fn task(dom: &Dom, id: Id) -> Option<bool> {
    if let Some(checked) = dom.attr(id, "data-checked") {
        return Some(checked == "true");
    }
    dom.descendants(id)
        .take_while(|&inner| !matches!(dom.name(inner), "ul" | "ol"))
        .find(|&inner| dom.name(inner) == "input" && dom.attr(inner, "type") == Some("checkbox"))
        .map(|inner| dom.attr(inner, "checked").is_some())
}

/// Level and kind of a paragraph that Word made part of a list. The style
/// says `mso-list:l0 level2 lfo1`, and the bullet or number is in the text.
fn word_list(dom: &Dom, id: Id) -> Option<(usize, ListKind)> {
    let list = property(dom.attr(id, "style")?, "mso-list")?;
    let level: usize = list.split(' ').find_map(|part| part.strip_prefix("level"))?.parse().ok()?;
    let marker = dom.descendants(id).find(|&inner| {
        let style = dom.attr(inner, "style").and_then(|style| property(style, "mso-list"));
        style.as_deref() == Some("ignore")
    })?;
    let marker = dom.content(marker);
    let marker = marker.trim_matches(|c: char| c.is_whitespace() || "().".contains(c));
    let kind = match marker.parse() {
        Ok(number) => ListKind::Ordered(Some(number)),
        // "o" is how Word draws a hollow bullet.
        _ if marker != "o" && marker.chars().all(|c| c.is_ascii_alphanumeric()) => ListKind::Ordered(None),
        _ => ListKind::Bullet,
    };
    Some((level.clamp(1, 9) - 1, kind))
}
