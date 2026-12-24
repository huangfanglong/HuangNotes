//! Markdown to blocks, by way of HTML: that reads the HTML inside Markdown
//! with the same rules.

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use serde_json::Value;

use super::prose;
use crate::book::media_type;
use crate::html::import_body;
use crate::outline::media::Media;
use crate::{Imported, ImportedMedia, children, kind, outline};

pub(super) fn document(markdown: &str) -> (Value, Vec<ImportedMedia>) {
    let (_, body) = front_matter(markdown);
    let (blocks, media) = blocks(body);
    (outline::document(blocks), media.found)
}

pub(super) fn read(markdown: &str) -> Imported {
    let (fields, body) = front_matter(markdown);
    let get = |names: &[&str]| {
        let found = fields.iter().find(|(name, _)| names.contains(&name.to_lowercase().as_str()));
        found.map(|(_, value)| value.clone())
    };
    let (blocks, media) = blocks(body);
    let found = Imported {
        title: get(&["title"]),
        author: get(&["author", "authors", "creator"]),
        media: media.found,
        ..Imported::default()
    };
    outline::split(blocks, found)
}

fn blocks(markdown: &str) -> (Vec<Value>, Media) {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_WIKILINKS;
    let markdown = prose::separate(markdown, options);
    let events = with_captions(with_wiki_links(&markdown, options));
    let mut html = String::with_capacity(markdown.len() * 2);
    pulldown_cmark::html::push_html(&mut html, events.into_iter());
    let (mut blocks, media) = import_body(&html);
    blocks.iter_mut().for_each(drop_empty_head);
    (blocks, media)
}

/// A table without a head has an empty one in Markdown.
fn drop_empty_head(block: &mut Value) {
    if kind(block) != "table" {
        return;
    }
    let is_empty = |cell: &Value| kind(cell) == "tableHeader" && crate::text::plain(cell).trim().is_empty();
    let rows = children(block);
    if rows.len() > 1 && children(&rows[0]).iter().all(is_empty) {
        let rest = rows[1..].to_vec();
        block["content"] = rest.into();
    }
}

/// Leaves `[[Note]]` and `[[Note|label]]` as they are written: which notes there
/// are is known only when a whole folder has been imported. An embedded note
/// becomes such a link.
fn with_wiki_links(source: &str, options: Options) -> Vec<Event<'_>> {
    let mut out = Vec::new();
    let mut events = Parser::new_ext(source, options).into_offset_iter();
    // An address behind the last link that has been taken in with it.
    let mut address = 0..0;
    while let Some((event, range)) = events.next() {
        if !is_wiki_link(&event) {
            match event {
                _ if address.is_empty() || range.start < address.start => out.push(event),
                _ if range.end <= address.end => {}
                Event::Text(_) if range.start < address.end => {
                    out.push(Event::Text(source[address.end..range.end].into()));
                }
                _ => out.push(event),
            }
            continue;
        }
        let mut depth = 1;
        while depth > 0
            && let Some((event, _)) = events.next()
        {
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) => depth -= 1,
                _ => {}
            }
        }
        let text = source[range.clone()].trim_start_matches('!');
        // `[[1]](address)` is how pages with references come out in Markdown.
        let after = source[range.end..].strip_prefix('(').and_then(|rest| rest.split_once(')'));
        if let Some((target, _)) = after
            && !target.contains(char::is_whitespace)
        {
            address = range.end..range.end + target.len() + 2;
            let tag =
                Tag::Link { link_type: LinkType::Inline, dest_url: target.into(), title: "".into(), id: "".into() };
            let end = tag.to_end();
            let label = text[1..text.len() - 1].into();
            out.extend([Event::Start(tag), Event::Text(label), Event::End(end)]);
            continue;
        }
        // Inside a table the bar has a backslash.
        let text = text.replace("\\|", "|").replace(['\r', '\n'], " ");
        out.extend([
            Event::InlineHtml("<span style=\"white-space: pre-wrap\">".into()),
            Event::Text(text.into()),
            Event::InlineHtml("</span>".into()),
        ]);
    }
    out
}

fn is_wiki_link(event: &Event) -> bool {
    match event {
        Event::Start(Tag::Link { link_type: LinkType::WikiLink { .. }, .. }) => true,
        // Anything embedded that is not a picture, sound or video is a note.
        Event::Start(Tag::Image { link_type: LinkType::WikiLink { .. }, dest_url, .. }) => {
            media_type(&[], None, dest_url).is_none()
        }
        _ => false,
    }
}

/// Turns a picture that is followed in its paragraph by a line break and text
/// into a figure with a caption, and a lone `#` into a scene break.
fn with_captions(events: Vec<Event>) -> Vec<Event> {
    let mut out = Vec::with_capacity(events.len());
    let mut at = 0;
    while at < events.len() {
        match &events[at] {
            Event::Start(Tag::Heading { .. }) if matches!(events.get(at + 1), Some(Event::End(TagEnd::Heading(_)))) => {
                out.push(Event::Rule);
                at += 1;
            }
            Event::Start(Tag::Paragraph) => {
                if let Some((image, caption, end)) = captioned(&events[at..]) {
                    out.push(Event::Html("<figure>".into()));
                    out.extend(events[at + 1..at + image].iter().cloned());
                    out.push(Event::Html("<figcaption>".into()));
                    out.extend(caption);
                    out.push(Event::Html("</figcaption></figure>\n".into()));
                    at += end;
                    continue;
                }
                out.push(events[at].clone());
            }
            event => out.push(event.clone()),
        }
        at += 1;
    }
    out
}

/// For a paragraph that is a picture with a caption: where the picture ends,
/// the caption, and where the paragraph ends.
fn captioned<'a>(events: &[Event<'a>]) -> Option<(usize, Vec<Event<'a>>, usize)> {
    let Some(Event::Start(Tag::Image { title, .. })) = events.get(1) else { return None };
    let image = 1 + end_of(&events[1..]) + 1;
    let end = end_of(events);
    let rest = &events[image..end];
    let caption = match rest.first() {
        // Only a title, as in `![](a.png "The pier")`.
        None if !title.is_empty() => vec![Event::Text(title.clone())],
        Some(Event::HardBreak) => rest[1..].to_vec(),
        // The other common way: a line in italics right under the picture.
        Some(Event::SoftBreak)
            if matches!(rest.get(1), Some(Event::Start(Tag::Emphasis))) && 1 + end_of(&rest[1..]) + 1 == rest.len() =>
        {
            rest[2..rest.len() - 1].to_vec()
        }
        _ => return None,
    };
    let has_image = caption.iter().any(|event| matches!(event, Event::Start(Tag::Image { .. })));
    (!caption.is_empty() && !has_image).then_some((image, caption, end + 1))
}

/// The number of the event that ends what the first one starts.
fn end_of(events: &[Event]) -> usize {
    let mut depth = 0usize;
    for (at, event) in events.iter().enumerate() {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 {
            return at;
        }
    }
    events.len().saturating_sub(1)
}

/// Fields that front matter often has, for files that write them in capitals.
const FIELDS: &[&str] = &["title", "author", "authors", "date", "tags", "aliases", "created", "updated", "status"];

/// The fields of YAML front matter, and the text after it.
fn front_matter(text: &str) -> (Vec<(String, String)>, &str) {
    let text = text.trim_start_matches('\u{feff}');
    let none = (Vec::new(), text);
    let Some(rest) = text.strip_prefix("---").map(|rest| rest.trim_start_matches([' ', '\t'])) else {
        return none;
    };
    let Some(rest) = rest.strip_prefix('\n').or_else(|| rest.strip_prefix("\r\n")) else {
        return none;
    };
    let mut end = 0;
    let mut lines = Vec::new();
    for line in rest.split_inclusive('\n') {
        end += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            let fields = fields(&lines);
            // Two scene breaks with text between them are no front matter, nor
            // is speech with the names of the speakers.
            let is_field = |(name, _): &(String, String)| {
                let is_plain = name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c));
                is_plain || FIELDS.contains(&name.to_lowercase().as_str())
            };
            return if !fields.iter().any(is_field) && lines.iter().any(|l| !l.is_empty()) {
                none
            } else {
                (fields, &rest[end..])
            };
        }
        lines.push(line.trim_end());
    }
    none
}

fn fields(lines: &[&str]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in lines {
        let inner = line.trim_start();
        if inner.is_empty() || inner.starts_with('#') {
            continue;
        }
        if inner.len() < line.len() || inner.starts_with("- ") {
            // The next entry of a list, or of a text over several lines.
            let Some((_, value)) = out.last_mut() else { return Vec::new() };
            let entry = inner.trim_start_matches("- ");
            let entry = unquote(entry.strip_prefix("name:").unwrap_or(entry));
            let glue = if inner.starts_with("- ") { ", " } else { " " };
            if !value.is_empty() && !entry.is_empty() {
                value.push_str(glue);
            }
            value.push_str(&entry);
            continue;
        }
        let Some((name, value)) = inner.split_once(':') else { return Vec::new() };
        let is_name = name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '));
        if !is_name || !(value.is_empty() || value.starts_with([' ', '\t'])) {
            return Vec::new();
        }
        let value = match value.trim() {
            "|" | ">" | "|-" | ">-" | "|+" | ">+" => String::new(),
            value => match value.strip_prefix('[').and_then(|value| value.strip_suffix(']')) {
                Some(list) => list.split(',').map(unquote).collect::<Vec<_>>().join(", "),
                None => unquote(value),
            },
        };
        out.push((name.trim().to_owned(), value));
    }
    out
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    let inside = |quote: char| value.strip_prefix(quote).and_then(|value| value.strip_suffix(quote));
    if let Some(value) = inside('"') {
        return value.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    if let Some(value) = inside('\'') {
        return value.replace("''", "'");
    }
    value.split(" #").next().unwrap_or("").trim_end().to_owned()
}
