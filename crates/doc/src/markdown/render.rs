//! Blocks to Markdown.

use serde_json::Value;

use crate::html::escape;
use crate::html::{self, HtmlOptions};
use crate::inline::{Marker, Span, spans};
use crate::outline::is_blank;
use crate::text::block_text;
use crate::{Book, attr, children, kind};

type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

pub(super) fn document(doc: &Value, media_path: Lookup, note_url: Lookup) -> String {
    let mut writer = Writer { media_path, note_url, shift: 0, notes: 0, footnotes: Vec::new() };
    let mut out = writer.blocks(&children(doc).iter().collect::<Vec<_>>());
    writer.write_footnotes(&mut out);
    out.push('\n');
    out
}

pub(super) fn book(book: &Book, media_path: Lookup) -> String {
    let mut out = String::from("---\n");
    let fields = [
        ("title", Some(&book.title)),
        ("subtitle", book.subtitle.as_ref()),
        ("author", book.author.as_ref()),
        ("language", Some(&book.language)),
        ("description", book.description.as_ref()),
    ];
    for (name, value) in fields {
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
            let value = value.replace('\\', "\\\\").replace('"', "\\\"");
            out.push_str(&format!("{name}: \"{value}\"\n"));
        }
    }
    out.push_str("---\n");
    let mut writer =
        Writer { media_path, note_url: &|_| None, shift: book.deepest_level().into(), notes: 0, footnotes: Vec::new() };
    for chapter in book.chapters() {
        if let Some(title) = chapter.title {
            let hashes = "#".repeat(chapter.level.min(6).into());
            out.push_str(&format!("\n{hashes} {}\n", heading_text(title)));
        }
        if !chapter.blocks.is_empty() {
            out.push('\n');
            out.push_str(&writer.blocks(&chapter.blocks));
            writer.write_footnotes(&mut out);
            out.push('\n');
        }
    }
    out
}

struct Writer<'a> {
    media_path: Lookup<'a>,
    note_url: Lookup<'a>,
    /// Added to the level of every heading.
    shift: usize,
    /// Footnotes written so far, and the texts of those still to come.
    notes: usize,
    footnotes: Vec<(usize, String)>,
}

impl Writer<'_> {
    /// Blocks with an empty line between them.
    fn blocks(&mut self, blocks: &[&Value]) -> String {
        let mut out = String::new();
        let mut other_marker = false;
        let mut aligned: Option<&str> = None;
        for (at, block) in blocks.iter().enumerate() {
            let before = at.checked_sub(1).map(|before| blocks[before]);
            // Two lists or quotes in a row would run together.
            let same = before.is_some_and(|before| kin(before) == kin(block));
            other_marker = same && !other_marker;
            let text = match kind(block) {
                "blockquote" if same => format!("<!-- -->\n\n{}", self.quote(block)),
                "bulletList" | "taskList" => self.list(block, if other_marker { "*" } else { "-" }),
                "orderedList" => self.list(block, if other_marker { ")" } else { "." }),
                _ => self.block(block),
            };
            if text.is_empty() {
                continue;
            }
            let align = alignment(block);
            if align != aligned && aligned.is_some() {
                out.push_str("\n\n</div>");
            }
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            if align != aligned
                && let Some(align) = align
            {
                out.push_str(&format!("<div align=\"{align}\">\n\n"));
            }
            aligned = align;
            out.push_str(&text);
        }
        if aligned.is_some() {
            out.push_str("\n\n</div>");
        }
        out
    }

    fn block(&mut self, block: &Value) -> String {
        match kind(block) {
            "paragraph" if is_blank(block) => "&nbsp;".into(),
            "paragraph" => self.paragraph(children(block)),
            "heading" => {
                let level = attr(block, "level").as_u64().unwrap_or(1).max(1) as usize + self.shift;
                let text = self.line(children(block), Place::Heading);
                if text.is_empty() { text } else { format!("{} {text}", "#".repeat(level.min(6))) }
            }
            "blockquote" => self.quote(block),
            "codeBlock" => {
                let text = block_text(block);
                let fence = "`".repeat((longest_run(&text, '`') + 1).max(3));
                let language = attr(block, "language").as_str().unwrap_or("");
                let language = language.split(|c: char| c.is_whitespace() || c == '`').next();
                format!("{fence}{}\n{text}\n{fence}", language.unwrap_or(""))
            }
            "horizontalRule" => "* * *".into(),
            "table" => self.table(block),
            "figure" => self.figure(block),
            "noteEmbed" => {
                let url = attr(block, "note").as_str().and_then(self.note_url);
                url.map_or_else(String::new, |url| format!("[{}]({})", plain(&url), address(&url)))
            }
            _ => String::new(),
        }
    }

    fn paragraph(&mut self, nodes: &[Value]) -> String {
        self.line(nodes, Place::Paragraph)
    }

    fn quote(&mut self, quote: &Value) -> String {
        let inner = self.blocks(&children(quote).iter().collect::<Vec<_>>());
        let lines = inner.lines().map(|line| if line.is_empty() { ">".into() } else { format!("> {line}") });
        lines.collect::<Vec<_>>().join("\n")
    }

    fn list(&mut self, list: &Value, marker: &str) -> String {
        let start = attr(list, "start").as_u64().unwrap_or(1).min(900_000_000);
        let is_plain = |item: &Value| children(item).iter().skip(1).all(|block| kind(block).ends_with("List"));
        let gap = if children(list).iter().all(is_plain) { "\n" } else { "\n\n" };
        let mut entries = Vec::new();
        for (number, item) in (start..).zip(children(list)) {
            let mut marker = match kind(list) {
                "orderedList" => format!("{number}{marker} "),
                _ => format!("{marker} "),
            };
            let indent = " ".repeat(marker.len());
            if kind(item) == "taskItem" {
                marker.push_str(if attr(item, "checked") == true { "[x] " } else { "[ ] " });
            }
            let mut blocks: Vec<&Value> = children(item).iter().collect();
            // A box needs text after it. Elsewhere the empty line can go.
            let first = if kind(item) != "taskItem" && blocks.first().is_some_and(|b| is_blank(b)) {
                blocks.remove(0);
                String::new()
            } else {
                blocks.first().map_or_else(String::new, |block| self.block(block))
            };
            let rest = blocks.get(1..).filter(|_| !first.is_empty()).unwrap_or(&blocks);
            let rest = if rest.is_empty() { String::new() } else { self.blocks(rest) };
            // Other lists cannot follow a paragraph without an empty line.
            let is_close = gap == "\n" && ["- ", "* ", "1. ", "1) "].iter().any(|marker| rest.starts_with(marker));
            let between = match first.is_empty() || rest.is_empty() {
                true => "",
                false if is_close => "\n",
                false => "\n\n",
            };
            let text = format!("{first}{between}{rest}");
            let mut lines = text.lines();
            let mut entry = format!("{marker}{}", lines.next().unwrap_or("")).trim_end().to_owned();
            for line in lines {
                entry.push('\n');
                if !line.is_empty() {
                    entry.push_str(&indent);
                    entry.push_str(line);
                }
            }
            entries.push(entry);
        }
        entries.join(gap)
    }

    fn table(&mut self, table: &Value) -> String {
        let rows: Vec<&[Value]> = children(table).iter().map(children).collect();
        let is_simple = |cell: &Value| {
            attr(cell, "colspan").as_u64().unwrap_or(1) == 1
                && attr(cell, "rowspan").as_u64().unwrap_or(1) == 1
                && matches!(children(cell), [] | [_])
                && children(cell).iter().all(|block| kind(block) == "paragraph")
        };
        let is_head = |cell: &Value| kind(cell) == "tableHeader";
        let has_head = rows.first().is_some_and(|row| row.iter().all(is_head));
        let body = rows.get(usize::from(has_head)..).unwrap_or(&[]);
        let is_grid =
            rows.iter().all(|row| row.iter().all(is_simple)) && body.iter().all(|row| !row.iter().any(is_head));
        if !is_grid {
            return self.html(table);
        }
        let columns = rows.iter().map(|row| row.len()).max().unwrap_or(0);
        let mut line = |row: &[Value]| {
            let mut out = String::from("|");
            for column in 0..columns {
                let block = row.get(column).and_then(|cell| children(cell).first());
                let text = block.map_or_else(String::new, |b| self.line(children(b), Place::Cell));
                out.push_str(&format!(" {text} |"));
            }
            out
        };
        // The first row of a Markdown table is always its head.
        let head = line(if has_head { rows[0] } else { &[] });
        let mut lines = vec![head, format!("|{}", " --- |".repeat(columns))];
        lines.extend(body.iter().map(|row| line(row)));
        lines.join("\n")
    }

    /// A block that Markdown cannot say.
    fn html(&mut self, block: &Value) -> String {
        let rendered = html::render::render(
            &[block],
            &HtmlOptions {
                media_url: &|file, _| (self.media_path)(file),
                note_url: self.note_url,
                scene_break: "* * *",
                heading_shift: self.shift as u8,
                xhtml: false,
                lazy: false,
                footnote_start: self.notes + 1,
            },
        );
        let mut out = rendered.html;
        out.push_str(&html::render_footnotes(&rendered.footnotes, self.notes + 1));
        self.notes += rendered.footnotes.len();
        // An empty line would end the block.
        out.trim_end().replace("\n\n", "\n&#10;")
    }

    fn figure(&mut self, figure: &Value) -> String {
        let text = |name: &str| attr(figure, name).as_str().unwrap_or("");
        let caption = self.paragraph(children(figure));
        let path = Some(text("file")).filter(|file| !file.is_empty()).and_then(self.media_path);
        let Some(path) = path else { return caption };
        let media = text("media");
        if !matches!(media, "video" | "audio") {
            let image = format!("![{}]({})", plain(text("alt")), address(&path));
            // The break tells a caption from a paragraph that follows.
            return if caption.is_empty() { image } else { format!("{image}\\\n{caption}") };
        }
        let flags: String = ["loop", "autoplay", "muted"]
            .into_iter()
            .filter(|name| attr(figure, name) == true)
            .map(|name| format!(" {name}"))
            .collect();
        let player = format!("<{media} src=\"{}\" controls{flags}></{media}>", escape(&path));
        if caption.is_empty() {
            return format!("<figure>\n{player}\n</figure>");
        }
        format!("<figure>\n{player}\n<figcaption>\n\n{caption}\n\n</figcaption>\n</figure>")
    }

    fn write_footnotes(&mut self, out: &mut String) {
        for (number, text) in self.footnotes.drain(..) {
            let mut lines = text.lines().filter(|line| !line.trim().is_empty()).map(paragraph_text);
            out.push_str(&format!("\n\n[^{number}]: {}", lines.next().unwrap_or_default()));
            for line in lines {
                out.push_str(&format!("\n\n    {line}"));
            }
        }
    }

    fn line(&mut self, nodes: &[Value], place: Place) -> String {
        let mut nodes = nodes;
        while let [first, rest @ ..] = nodes
            && kind(first) == "hardBreak"
        {
            nodes = rest;
        }
        while let [rest @ .., last] = nodes
            && kind(last) == "hardBreak"
        {
            nodes = rest;
        }
        let start = (self.notes, self.footnotes.len());
        let (text, unsure) = self.render_line(nodes, place, true);
        if !unsure {
            return text;
        }
        // Signs that can both open and close may pair up in another way than
        // meant. Tags cannot, so both have to read the same.
        self.notes = start.0;
        self.footnotes.truncate(start.1);
        let (tagged, _) = self.render_line(nodes, place, false);
        if super::parse(&text).0 == super::parse(&tagged).0 { text } else { tagged }
    }

    /// Emphasis is written with signs or with tags. True when the signs could
    /// be taken in more than one way.
    fn render_line(&mut self, nodes: &[Value], place: Place, signs: bool) -> (String, bool) {
        let mut line = Inline { writer: self, place, fresh: Fresh::Block, signs, unsure: false };
        let pieces = line.pieces(&spans(nodes));
        let text = line.join(&pieces, ' ', ' ');
        (text.trim_end().to_owned(), line.unsure)
    }
}

/// Blocks that run together when they stand next to each other.
fn kin(block: &Value) -> &str {
    match kind(block) {
        "taskList" => "bulletList",
        kind @ ("bulletList" | "orderedList" | "blockquote") => kind,
        _ => "",
    }
}

fn alignment(block: &Value) -> Option<&'static str> {
    if is_blank(block) || !matches!(kind(block), "paragraph" | "heading") {
        return None;
    }
    ["center", "right"].into_iter().find(|&align| attr(block, "textAlign") == align)
}

fn longest_run(text: &str, wanted: char) -> usize {
    text.split(|c| c != wanted).map(str::len).max().unwrap_or(0)
}

/// Where a line of text stands. It decides how a line break is written.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Paragraph,
    Heading,
    Cell,
}

/// What stands on the line already.
#[derive(Clone, Copy, PartialEq)]
enum Fresh {
    /// Nothing: the block begins.
    Block,
    /// Nothing: there was a line break.
    Line,
    No,
}

/// Rendered text, or emphasis that still has to know its neighbours.
enum Piece {
    Text(String),
    Emphasis { lead: String, core: String, trail: String, sign: &'static str, tag: &'static str },
}

struct Inline<'w, 'a> {
    writer: &'w mut Writer<'a>,
    place: Place,
    fresh: Fresh,
    signs: bool,
    unsure: bool,
}

impl Inline<'_, '_> {
    fn pieces(&mut self, spans: &[Span]) -> Vec<Piece> {
        spans
            .iter()
            .map(|span| match span {
                Span::Node(node) => Piece::Text(self.leaf(node)),
                Span::Mark(mark, inner) => self.marked(mark, inner),
            })
            .collect()
    }

    fn leaf(&mut self, node: &Value) -> String {
        match kind(node) {
            "text" => self.text(node["text"].as_str().unwrap_or("")),
            "hardBreak" if self.place == Place::Paragraph => {
                self.fresh = Fresh::Line;
                "\\\n".into()
            }
            "hardBreak" => "<br>".into(),
            "footnote" => {
                self.fresh = Fresh::No;
                self.writer.notes += 1;
                let number = self.writer.notes;
                let text = attr(node, "text").as_str().unwrap_or("").to_owned();
                self.writer.footnotes.push((number, text));
                format!("[^{number}]")
            }
            _ => String::new(),
        }
    }

    fn text(&mut self, text: &str) -> String {
        let rest = if self.fresh == Fresh::No { text } else { text.trim_start_matches([' ', '\t']) };
        let mut out = String::new();
        if self.fresh == Fresh::Line {
            // An indent in verse. Markdown would drop plain spaces.
            out.push_str(&"&nbsp;".repeat(text.len() - rest.len()));
        }
        if rest.is_empty() {
            return out;
        }
        let starts_line = self.fresh != Fresh::No && self.place == Place::Paragraph && out.is_empty();
        out.push_str(&if starts_line { paragraph_text(rest) } else { plain(rest) });
        self.fresh = Fresh::No;
        match self.place {
            Place::Cell => out.replace('|', "\\|"),
            // `# C#` would lose its last sign.
            Place::Heading => out.replace('#', "\\#"),
            Place::Paragraph => out,
        }
    }

    fn marked(&mut self, mark: &Value, inner: &[Span]) -> Piece {
        let value = |name: &str| attr(mark, name).as_str().unwrap_or("");
        if kind(mark) == "code" {
            return Piece::Text(self.code(inner));
        }
        let pieces = self.pieces(inner);
        let mut emphasis = |sign, tag| {
            // Next to white space signs have no effect, so it goes outside.
            let text = self.join(&pieces, ' ', ' ');
            let (lead, rest) = text.split_at(text.len() - text.trim_start().len());
            let (core, trail) = rest.split_at(rest.trim_end().len());
            Piece::Emphasis { lead: lead.into(), core: core.into(), trail: trail.into(), sign, tag }
        };
        let (open, close) = match kind(mark) {
            "bold" => return emphasis("**", "strong"),
            "italic" => return emphasis("*", "em"),
            "strike" => return emphasis("~~", "s"),
            "underline" => ("<u>".into(), "</u>".into()),
            "subscript" => ("<sub>".into(), "</sub>".into()),
            "superscript" => ("<sup>".into(), "</sup>".into()),
            "highlight" => (Marker::of(mark).tag(), "</mark>".into()),
            "ruby" => ("<ruby>".into(), format!("<rt>{}</rt></ruby>", plain(value("rt")))),
            "link" => {
                let href = value("href");
                let href = match href.strip_prefix("note:") {
                    Some(id) => (self.writer.note_url)(id),
                    None => html::url::link(href, None),
                };
                match href {
                    Some(href) => ("[".into(), format!("]({})", address(&href))),
                    None => (String::new(), String::new()),
                }
            }
            _ => (String::new(), String::new()),
        };
        // The signs around the text count as punctuation.
        let around = if open.is_empty() { ' ' } else { '>' };
        Piece::Text(format!("{open}{}{close}", self.join(&pieces, around, '<')))
    }

    fn code(&mut self, inner: &[Span]) -> String {
        let mut text = String::new();
        for span in inner {
            match span {
                Span::Node(node) if kind(node) == "text" => {
                    text.push_str(node["text"].as_str().unwrap_or(""));
                }
                // Between backticks nothing else has a meaning.
                _ => {
                    let pieces = self.pieces(inner);
                    return format!("<code>{}</code>", self.join(&pieces, '>', '<'));
                }
            }
        }
        self.fresh = Fresh::No;
        let signs = "`".repeat(longest_run(&text, '`') + 1);
        let signs = if text.contains('`') { signs } else { "`".into() };
        let pad = if text.starts_with(['`', ' ']) || text.ends_with(['`', ' ']) { " " } else { "" };
        let text = if self.place == Place::Cell { text.replace('|', "\\|") } else { text };
        format!("{signs}{pad}{text}{pad}{signs}")
    }

    /// Puts pieces together. Signs for emphasis work only next to certain
    /// characters, and in Chinese and Japanese, where quotation marks touch the
    /// words around them, they often do not. Then the emphasis is written as
    /// HTML.
    fn join(&mut self, pieces: &[Piece], before: char, after: char) -> String {
        let mut out = String::new();
        for (at, piece) in pieces.iter().enumerate() {
            let (lead, core, trail, sign, tag) = match piece {
                Piece::Text(text) => {
                    // "Stop!" before a link or a footnote would make a picture.
                    if text.starts_with('[') && out.ends_with('!') {
                        out.insert(out.len() - 1, '\\');
                    }
                    // A bracket right after a footnote, even one with a backslash,
                    // would be read as one with it, and a colon as the start of
                    // its text.
                    if out.ends_with(']') && !out.ends_with("\\]") {
                        let is_bracket = text.trim_start_matches('\\').starts_with(['[', '(']);
                        out.push_str(match is_bracket && !text.starts_with("[^") {
                            true => "<!-- -->",
                            false if text.starts_with(':') => "\\",
                            false => "",
                        });
                    }
                    out.push_str(text);
                    continue;
                }
                Piece::Emphasis { lead, core, trail, sign, tag } => (lead, core, trail, *sign, *tag),
            };
            out.push_str(lead);
            if core.is_empty() {
                out.push_str(trail);
                continue;
            }
            let follows = pieces[at + 1..].iter().find_map(|next| match next {
                Piece::Text(text) => text.chars().next(),
                Piece::Emphasis { lead, sign, .. } => lead.chars().chain(sign.chars()).next(),
            });
            let before = out.chars().next_back().unwrap_or(before);
            let after = trail.chars().next().or(follows).unwrap_or(after);
            let is_sign = |c: char| sign.starts_with(c);
            let first = core.trim_start_matches(is_sign).chars().next().unwrap_or(' ');
            let last = core.trim_end_matches(is_sign).chars().next_back().unwrap_or(' ');
            let works =
                |inner: char, outer: char| inner.is_alphanumeric() || outer.is_whitespace() || is_punctuation(outer);
            let works = works(first, before) && works(last, after);
            if self.signs && works && !is_sign(before) && !is_sign(after) && !core.contains('\n') {
                let two_ways = |inner: char, outer: char| {
                    !outer.is_whitespace() && (outer.is_alphanumeric() || !inner.is_alphanumeric())
                };
                self.unsure |= two_ways(first, before) || two_ways(last, after);
                out.push_str(&format!("{sign}{core}{sign}"));
            } else {
                out.push_str(&format!("<{tag}>{core}</{tag}>"));
            }
            out.push_str(trail);
        }
        out
    }
}

/// Characters that are punctuation for certain. A sign with a letter outside
/// and punctuation inside does nothing.
fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(c as u32,
            0x2010..=0x2027 | 0x2030..=0x2043 | 0x3001..=0x3003 | 0x3008..=0x3011
            | 0x3014..=0x301F | 0xFF01..=0xFF03 | 0xFF05..=0xFF0A | 0xFF0C..=0xFF0F
            | 0xFF1A | 0xFF1B | 0xFF1F | 0xFF20)
}

/// Escapes everything that means something inside a line.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '~' => {
                out.push('\\');
                out.push(c);
            }
            '&' if is_entity(&text[at + 1..]) => out.push_str("&amp;"),
            '\n' | '\r' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// Whether what follows an ampersand makes it a character reference.
fn is_entity(rest: &str) -> bool {
    let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '#').unwrap_or(rest.len());
    end > 0 && rest[end..].starts_with(';')
}

/// Escapes also what means something at the start of a line.
fn paragraph_text(text: &str) -> String {
    let out = plain(text.trim_start_matches([' ', '\t']));
    if out.starts_with(['#', '>', '+', '-', '=', ':', '|']) {
        return format!("\\{out}");
    }
    // "1." and "1)" begin a list.
    let digits = out.len() - out.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && out[digits..].starts_with(['.', ')']) {
        return format!("{}\\{}", &out[..digits], &out[digits..]);
    }
    out
}

fn heading_text(title: &str) -> String {
    plain(&title.split_whitespace().collect::<Vec<_>>().join(" ")).replace('#', "\\#")
}

/// An address as it goes between round brackets.
fn address(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for (at, c) in url.char_indices() {
        match c {
            '<' | '>' | '\\' => out.push_str(&format!("%{:02X}", c as u32)),
            '&' if is_entity(&url[at + 1..]) => out.push_str("&amp;"),
            _ if c.is_control() => {}
            _ => out.push(c),
        }
    }
    if out.is_empty() || out.contains([' ', '(', ')']) { format!("<{out}>") } else { out }
}
