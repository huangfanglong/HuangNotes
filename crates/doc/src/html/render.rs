//! Blocks to HTML.

use std::fmt::Write;

use serde_json::Value;

use super::{HtmlOptions, Rendered, url};
use crate::inline::{Marker, Span, spans};
use crate::{attr, children, kind};

pub(crate) fn render(blocks: &[&Value], options: &HtmlOptions) -> Rendered {
    let mut writer = Writer { options, out: String::new(), footnotes: Vec::new(), fresh: true };
    for block in blocks {
        writer.block(block);
    }
    Rendered { html: writer.out, footnotes: writer.footnotes }
}

/// Escapes text for HTML and XML, and drops the characters XML has no place for.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{fffe}' | '\u{ffff}' => {}
            _ if c.is_control() && !matches!(c, '\t' | '\n') => {}
            _ => out.push(c),
        }
    }
    out
}

struct Writer<'a> {
    options: &'a HtmlOptions<'a>,
    out: String,
    footnotes: Vec<String>,
    /// Nothing is on the line yet, so a browser would drop spaces.
    fresh: bool,
}

impl Writer<'_> {
    fn blocks(&mut self, blocks: &[Value]) {
        for block in blocks {
            self.block(block);
        }
    }

    fn block(&mut self, block: &Value) {
        match kind(block) {
            "paragraph" => self.textblock("p", block),
            "heading" => {
                let level = attr(block, "level").as_u64().unwrap_or(1).clamp(1, 6);
                let level = (level + u64::from(self.options.heading_shift)).min(6);
                self.textblock(&format!("h{level}"), block);
            }
            "blockquote" => {
                self.out.push_str("<blockquote>\n");
                self.blocks(children(block));
                self.out.push_str("</blockquote>\n");
            }
            "bulletList" => self.list("<ul>", "</ul>", block),
            "taskList" => self.list("<ul class=\"tasks\">", "</ul>", block),
            "orderedList" => match attr(block, "start").as_i64() {
                None | Some(1) => self.list("<ol>", "</ol>", block),
                Some(start) => self.list(&format!("<ol start=\"{start}\">"), "</ol>", block),
            },
            "codeBlock" => {
                let language = attr(block, "language").as_str().filter(|name| !name.is_empty());
                let class = language.map(|name| format!(" class=\"language-{}\"", escape(name)));
                let text = escape(&crate::text::block_text(block));
                let class = class.unwrap_or_default();
                self.push(format_args!("<pre><code{class}>{text}</code></pre>\n"));
            }
            "horizontalRule" => self.scene_break(),
            "table" => self.table(block),
            "figure" => self.figure(block),
            "noteEmbed" => {
                let url = attr(block, "note").as_str().and_then(self.options.note_url);
                if let Some(url) = url.map(|url| escape(&url)) {
                    self.push(format_args!("<p class=\"note-embed\"><a href=\"{url}\">{url}</a></p>\n"));
                }
            }
            _ => {}
        }
    }

    fn push(&mut self, text: std::fmt::Arguments) {
        // Writing to a string cannot fail.
        let _ = self.out.write_fmt(text);
    }

    /// The end of an element that has no content.
    fn end_void(&mut self) {
        self.out.push_str(if self.options.xhtml { " />" } else { ">" });
    }

    fn line_break(&mut self) {
        self.out.push_str("<br");
        self.end_void();
        self.fresh = true;
    }

    fn flag(&mut self, name: &str, on: bool) {
        match (on, self.options.xhtml) {
            (true, true) => self.push(format_args!(" {name}=\"{name}\"")),
            (true, false) => self.push(format_args!(" {name}")),
            _ => {}
        }
    }

    fn textblock(&mut self, name: &str, block: &Value) {
        self.push(format_args!("<{name}{}>", align(block)));
        if children(block).is_empty() {
            self.line_break();
        }
        self.inline(children(block));
        self.push(format_args!("</{name}>\n"));
    }

    fn scene_break(&mut self) {
        let text = escape(self.options.scene_break.trim());
        // Without a style sheet the ornament would stand on the left.
        let style = if self.options.xhtml { "" } else { " style=\"text-align: center\"" };
        self.push(format_args!("<p class=\"scene-break\"{style}>{text}"));
        if text.is_empty() {
            self.line_break();
        }
        self.out.push_str("</p>\n");
    }

    fn list(&mut self, open: &str, close: &str, list: &Value) {
        self.push(format_args!("{open}\n"));
        for item in children(list) {
            self.out.push_str("<li>");
            if kind(item) == "taskItem" {
                let checked = attr(item, "checked") == true;
                if self.options.xhtml {
                    self.out.push_str(if checked { "☑ " } else { "☐ " });
                } else {
                    self.out.push_str("<input type=\"checkbox\" disabled");
                    self.flag("checked", checked);
                    self.out.push_str("> ");
                }
            }
            self.content(item);
            self.out.push_str("</li>\n");
        }
        self.push(format_args!("{close}\n"));
    }

    /// The blocks of an entry or cell. A single plain paragraph goes without
    /// its element.
    fn content(&mut self, holder: &Value) {
        let mut blocks = children(holder);
        if let [first, rest @ ..] = blocks
            && kind(first) == "paragraph"
            && align(first).is_empty()
            && !rest.iter().any(|block| kind(block) == "paragraph")
        {
            self.inline(children(first));
            blocks = rest;
            if !rest.is_empty() {
                self.out.push('\n');
            }
        }
        self.blocks(blocks);
    }

    fn table(&mut self, table: &Value) {
        let is_head = |row: &&Value| children(row).iter().all(|cell| kind(cell) == "tableHeader");
        let rows = children(table);
        let head = rows.iter().take_while(is_head).count();
        self.out.push_str("<table>\n");
        for (name, rows) in [("thead", &rows[..head]), ("tbody", &rows[head..])] {
            if rows.is_empty() {
                continue;
            }
            self.push(format_args!("<{name}>\n"));
            for row in rows {
                self.out.push_str("<tr>");
                for cell in children(row) {
                    let name = if kind(cell) == "tableHeader" { "th" } else { "td" };
                    self.push(format_args!("<{name}"));
                    for span in ["colspan", "rowspan"] {
                        if let Some(cells) = attr(cell, span).as_u64().filter(|&cells| cells > 1) {
                            self.push(format_args!(" {span}=\"{cells}\""));
                        }
                    }
                    self.out.push('>');
                    self.content(cell);
                    self.push(format_args!("</{name}>"));
                }
                self.out.push_str("</tr>\n");
            }
            self.push(format_args!("</{name}>\n"));
        }
        self.out.push_str("</table>\n");
    }

    fn figure(&mut self, figure: &Value) {
        let text = |name: &str| attr(figure, name).as_str().unwrap_or("");
        let media = ["video", "audio"].into_iter().find(|&media| media == text("media"));
        let media = media.unwrap_or("image");
        let url = Some(text("file")).filter(|file| !file.is_empty());
        let url = url.and_then(|file| (self.options.media_url)(file, media));
        let caption = children(figure);
        if url.is_none() && caption.is_empty() {
            return;
        }
        let known = |name: &str, names: &[&'static str]| names.iter().copied().find(|&known| known == text(name));
        let size = known("size", &["small", "wide", "full"]).unwrap_or("column");
        self.push(format_args!("<figure class=\"figure-{size}"));
        if let Some(side) = known("float", &["left", "right"]) {
            self.push(format_args!(" figure-{side}"));
        }
        self.out.push_str("\">\n");
        if let Some(url) = url {
            let (url, alt) = (escape(&url), escape(text("alt")));
            match media {
                "image" => {
                    self.push(format_args!("<img src=\"{url}\" alt=\"{alt}\""));
                    self.pixels(figure);
                    if self.options.lazy {
                        self.out.push_str(" loading=\"lazy\" decoding=\"async\"");
                    }
                    self.end_void();
                }
                _ => {
                    self.push(format_args!("<{media} src=\"{url}\""));
                    self.flag("controls", true);
                    if media == "video" {
                        self.pixels(figure);
                        for name in ["loop", "autoplay", "muted"] {
                            self.flag(name, attr(figure, name) == true);
                        }
                        if self.options.lazy {
                            self.out.push_str(" preload=\"metadata\"");
                        }
                    }
                    // Shown by programs that cannot play it.
                    let instead = if alt.is_empty() { media } else { &alt };
                    self.push(format_args!("><p>{instead}</p></{media}>"));
                }
            }
            self.out.push('\n');
        }
        if !caption.is_empty() {
            self.out.push_str("<figcaption>");
            self.inline(caption);
            self.out.push_str("</figcaption>\n");
        }
        self.out.push_str("</figure>\n");
    }

    fn pixels(&mut self, figure: &Value) {
        let sides = (attr(figure, "width").as_u64(), attr(figure, "height").as_u64());
        if let (Some(width), Some(height)) = sides {
            self.push(format_args!(" width=\"{width}\" height=\"{height}\""));
        }
    }

    fn inline(&mut self, nodes: &[Value]) {
        self.fresh = true;
        self.spans(&spans(nodes));
    }

    fn spans(&mut self, spans: &[Span]) {
        for span in spans {
            match span {
                Span::Node(node) => self.leaf(node),
                Span::Mark(mark, inner) => self.marked(mark, inner),
            }
        }
    }

    fn leaf(&mut self, node: &Value) {
        match kind(node) {
            "text" => {
                let text = node["text"].as_str().unwrap_or("");
                let rest = if self.fresh { text.trim_start_matches([' ', '\t']) } else { text };
                // An indent in verse. A browser would drop plain spaces.
                self.out.push_str(&"\u{a0}".repeat(text.len() - rest.len()));
                self.out.push_str(&escape(rest));
                self.fresh &= rest.is_empty();
            }
            "hardBreak" => self.line_break(),
            "footnote" => {
                let text = escape(attr(node, "text").as_str().unwrap_or("").trim());
                let br = if self.options.xhtml { "<br />" } else { "<br>" };
                self.footnotes.push(text.replace('\n', br));
                let number = self.options.footnote_start + self.footnotes.len() - 1;
                let kind = if self.options.xhtml { "epub:type=\"noteref\" " } else { "" };
                self.push(format_args!(
                    "<sup class=\"footnote-ref\"><a {kind}role=\"doc-noteref\" \
                     href=\"#fn{number}\" id=\"fnref{number}\">{number}</a></sup>"
                ));
            }
            _ => {}
        }
    }

    fn marked(&mut self, mark: &Value, inner: &[Span]) {
        let value = |name: &str| attr(mark, name).as_str().unwrap_or("");
        let close = match kind(mark) {
            "bold" => self.open("<strong>", "</strong>"),
            "italic" => self.open("<em>", "</em>"),
            "underline" => self.open("<u>", "</u>"),
            "strike" => self.open("<s>", "</s>"),
            "code" => self.open("<code>", "</code>"),
            "subscript" => self.open("<sub>", "</sub>"),
            "superscript" => self.open("<sup>", "</sup>"),
            "ruby" => {
                self.out.push_str("<ruby>");
                self.spans(inner);
                let rt = escape(value("rt"));
                return self.push(format_args!("<rp>(</rp><rt>{rt}</rt><rp>)</rp></ruby>"));
            }
            "highlight" => {
                self.out.push_str(&Marker::of(mark).tag());
                "</mark>"
            }
            "link" => {
                let href = value("href");
                let href = match href.strip_prefix("note:") {
                    Some(id) => (self.options.note_url)(id),
                    None => url::link(href, None),
                };
                match href {
                    Some(href) => {
                        self.push(format_args!("<a href=\"{}\">", escape(&href)));
                        "</a>"
                    }
                    None => "",
                }
            }
            _ => "",
        };
        self.spans(inner);
        self.out.push_str(close);
    }

    fn open(&mut self, open: &str, close: &'static str) -> &'static str {
        self.out.push_str(open);
        close
    }
}

fn align(block: &Value) -> String {
    match attr(block, "textAlign").as_str() {
        Some(align @ ("center" | "right" | "justify")) => {
            format!(" style=\"text-align: {align}\"")
        }
        _ => String::new(),
    }
}
