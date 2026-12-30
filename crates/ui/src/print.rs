//! Printing. A browser does it, because it knows how to break a text into pages and
//! where the system's printers are, and saves a PDF. It gets the whole book in one file.

use std::collections::BTreeMap;
use std::fmt::Write;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use huangnotes_base::api::{self, Result};
use huangnotes_base::face::Face;
use huangnotes_base::fonts;
use huangnotes_base::look::{Look, OwnLook, Paragraphs};
use serde::Deserialize;
use serde_json::Value;

use crate::underway;

/// A book or a note, as the core puts it together for reading.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Printed {
    pub title: String,
    pub subtitle: Option<String>,
    pub author: Option<String>,
    pub language: String,
    pub cover: Option<String>,
    pub scene_break: String,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Part {
    pub id: String,
    /// Nothing where a scene or a text without a printed title begins.
    pub title: Option<String>,
    pub level: u32,
    /// For printing, the finished page. For reading, the text as it is stored.
    pub html: String,
    pub footnotes: Vec<String>,
    pub doc: Value,
    /// How its text is set, where that differs from the book.
    pub look: Option<Value>,
    /// What the note is called, if its text hasn't arrived from another device yet.
    pub underway: Option<String>,
}

const STYLE: &str = "
@page { margin: 22mm 20mm; }
* { box-sizing: border-box; }
body { margin: 0; font-size: 11pt; line-height: 1.5; color: black; font-variant-ligatures: common-ligatures;
  overflow-wrap: break-word; }
h1, h2, h3, h4, p, blockquote, pre, ul, ol, table, figure { margin: 0; }
.titlepage { break-after: page; padding-top: 24vh; text-align: center; }
.titlepage img { max-width: 320px; max-height: 60vh; margin-bottom: 1.6em; }
.titlepage h1 { font-size: 2em; line-height: 1.2; }
.titlepage p { margin-top: 0.3em; }
section.chapter ~ section.chapter { break-before: page; }
section.chapter { padding-top: 3.4em; }
.heading { margin-bottom: 1.5em; text-align: center; break-after: avoid; line-height: 1.2; font-weight: 640; }
h2.heading { font-size: 1.5em; }
h3.heading { font-size: 1.25em; }
section > :is(h3, h4):not(.heading) { margin: 1.9em 0 0.6em; font-weight: 640; line-height: 1.22; break-after: avoid; }
section > h3:not(.heading) { font-size: 1.12em; }
section > h4 { font-size: 1em; }
.indent p + p { text-indent: 1.55em; }
.space p + p { margin-top: 0.85em; }
.justify p { text-align: justify; hyphens: auto; }
[style*='text-align'] { text-indent: 0 !important; }
.scene, p.scene-break { margin: 1.5em 0 !important; text-align: center; text-indent: 0 !important; white-space: pre; }
p.scene-break + p { text-indent: 0; }
.underway { text-align: center; font-style: italic; }
blockquote { margin: 1.1em 0; padding: 0 2em; font-size: 0.96em; }
ul, ol { margin: 0.8em 0; padding-left: 1.5em; }
li :is(p, ul, ol) { margin: 0; text-indent: 0 !important; }
ul.tasks { padding-left: 0.1em; list-style: none; }
code, pre { font-family: 'Cascadia Code', Consolas, monospace; font-size: 0.82em; }
pre { margin: 1.1em 0; padding: 14px 16px; background: #f2f2f2; white-space: pre-wrap; }
a { color: inherit; }
mark { color: inherit; }
sub, sup { line-height: 0; }
table { width: 100%; margin: 1.2em 0; border-collapse: collapse; font: 0.8em / 1.45 'Segoe UI', sans-serif; }
td, th { padding: 7px 10px; border: 1px solid #ccc; text-align: left; vertical-align: top; }
figure { margin: 1.5em 0; break-inside: avoid; text-align: center; }
figure img { max-width: 100%; max-height: 88vh; height: auto; }
.figure-small { width: 58%; margin-inline: auto; }
.figure-left { float: left; width: 44%; margin: 0.35em 1.5em 0.7em 0; }
.figure-right { float: right; width: 44%; margin: 0.35em 0 0.7em 1.5em; }
figcaption { margin-top: 0.65em; font-size: 0.8em; line-height: 1.45; }
.footnotes { margin-top: 2.4em; padding: 0.9em 0 0 1.5em; border-top: 1px solid #ccc; font-size: 0.82em; }
";

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn data(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", BASE64_STANDARD.encode(bytes))
}

/// The type of a picture, by how its file begins.
fn mime(bytes: &[u8]) -> &'static str {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, ..] => "image/jpeg",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', ..] => "image/webp",
        [b'<', ..] => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn font(family: &str, url: &str, weight: (f32, f32), italic: bool, letters: &str) -> String {
    let style = if italic { "italic" } else { "normal" };
    let (from, to) = weight;
    format!(
        "@font-face {{ font-family: '{family}'; font-style: {style}; font-weight: {from} {to}; src: url({url}); {letters} }}\n"
    )
}

/// The rules that bring a typeface along, and what it is called in them.
async fn typeface(face: &Face) -> (String, String) {
    let mut rules = String::new();
    let stand_in = "Literata, 'Source Han Serif SC', 'Noto Serif CJK SC', SimSun, serif";
    match face {
        Face::Included(included) => {
            let name = included.family.split(',').next().unwrap_or_default().trim();
            for file in fonts::files(name) {
                let letters: Vec<String> =
                    file.letters.iter().map(|range| format!("U+{:X}-{:X}", range.start(), range.end())).collect();
                let letters = format!("unicode-range: {};", letters.join(", "));
                rules += &font(name, &data("font/woff2", file.bytes), file.weight, file.italic, &letters);
            }
            (rules, format!("'{name}', {stand_in}"))
        }
        Face::Own(own) => {
            let name = own.name.replace(['\'', '\\', '<'], " ");
            for file in &own.files {
                // One that isn't here yet is left to the computer's own fonts.
                if let Ok(bytes) = api::file(&file.file, None).await {
                    let weight = (file.weight[0], file.weight[1]);
                    rules += &font(&name, &data("font/ttf", &bytes), weight, file.italic, "");
                }
            }
            (rules, format!("'{name}', {stand_in}"))
        }
    }
}

/// The hashes of the files that a text shows.
fn files(html: &str) -> impl Iterator<Item = &str> {
    html.split("media:")
        .skip(1)
        .filter_map(|rest| rest.get(..64))
        .filter(|hash| hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Everything in one page, which opens the dialog for printing by itself.
pub async fn page(book: &Printed, look: &Look) -> Result<String> {
    let mut pictures = BTreeMap::new();
    let shown = book.parts.iter().flat_map(|part| files(&part.html)).chain(book.cover.as_deref());
    for hash in shown {
        if !pictures.contains_key(hash) {
            let url = match api::file(hash, Some(1920)).await {
                Ok(bytes) => data(mime(&bytes), &bytes),
                // It may still come with a sync. The text can be printed without it.
                Err(_) => String::new(),
            };
            pictures.insert(hash.to_owned(), url);
        }
    }
    let (rules, family) = typeface(&look.face).await;
    let mut out = String::new();
    let (title, language) = (escape(&book.title), escape(&book.language));
    let _ = write!(
        out,
        "<!doctype html>\n<html lang=\"{language}\">\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n\
         <style>\n{rules}{STYLE}body {{ font-family: {family}; }}\n</style>\n</head>\n<body>\n<div class=\"titlepage\">\n"
    );
    if let Some(cover) = book.cover.as_ref().and_then(|cover| pictures.get(cover)).filter(|url| !url.is_empty()) {
        let _ = writeln!(out, "<img src=\"{cover}\" alt=\"\">");
    }
    let _ = writeln!(out, "<h1>{title}</h1>");
    for line in [&book.subtitle, &book.author].into_iter().flatten() {
        let _ = writeln!(out, "<p>{}</p>", escape(line));
    }
    out.push_str("</div>\n");
    let mut number = 1;
    for (at, part) in book.parts.iter().enumerate() {
        let look = look.clone().with(&OwnLook::read(part.look.as_ref()));
        let mut class = vec![if look.paragraphs == Paragraphs::Indent { "indent" } else { "space" }];
        class.extend(look.justify.then_some("justify"));
        class.extend(part.title.is_some().then_some("chapter"));
        let _ = writeln!(out, "<section class=\"{}\">", class.join(" "));
        if let Some(title) = &part.title {
            let name = if part.level > 1 { "h3" } else { "h2" };
            let _ = writeln!(out, "<{name} class=\"heading\">{}</{name}>", escape(title));
        } else if at > 0 {
            let _ = writeln!(out, "<p class=\"scene\">{}</p>", escape(&book.scene_break));
        }
        let mut html = part.html.replace(" loading=\"lazy\"", "");
        for (hash, url) in &pictures {
            html = html.replace(&format!("media:{hash}"), url);
        }
        match &part.underway {
            Some(title) => {
                let _ = writeln!(out, "<p class=\"underway\">{}</p>", escape(&underway::gap(title)));
            }
            None => out.push_str(&html),
        }
        if !part.footnotes.is_empty() {
            let _ = writeln!(out, "<ol class=\"footnotes\" start=\"{number}\">");
            // Written by the core, like the text itself.
            for note in &part.footnotes {
                let _ = writeln!(out, "<li>{note}</li>");
            }
            out.push_str("</ol>\n");
            number += part.footnotes.len();
        }
        out.push_str("</section>\n");
    }
    out.push_str(
        "<script>addEventListener('load', () => document.fonts.ready.then(() => print()))</script>\n</body>\n</html>\n",
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_a_text_are_found() {
        let hash = "ab".repeat(32);
        let html = format!("<img src=\"media:{hash}\"> media:short <img src=\"media:{hash}\">");
        assert_eq!(files(&html).collect::<Vec<_>>(), [&hash, &hash]);
        assert_eq!(mime(&[0x89, b'P', b'N', b'G', 0]), "image/png");
    }
}
