//! EPUB to sections.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde_json::Value;

use super::contents::{self, Entry};
use crate::docx::package::Package;
use crate::docx::xml::{self, Element};
use crate::html::css::Sheet;
use crate::html::dom::{Dom, Id};
use crate::html::notes::{self, Page};
use crate::html::parse::{Reader, collapse};
use crate::html::url;
use crate::outline;
use crate::outline::media::Media;
use crate::text::block_text;
use crate::{FormatError, Imported, ImportedMedia, ImportedSource, kind};

pub(super) fn read(bytes: &[u8]) -> Result<Imported, FormatError> {
    let mut package = Package::open(bytes).ok_or(FormatError::NotEpub)?;
    let path = package_path(&mut package)?;
    let text = package.text(&path)?.ok_or_else(|| FormatError::Missing(path.clone()))?;
    let opf = xml::parse(&text, &path)?;
    let items = manifest(&opf, &path);
    let about = About::read(&opf);
    let spine = spine(&opf, &items);
    refuse_protected(&mut package, &spine)?;

    let pages = pages(&mut package, &spine, &items)?;
    if pages.is_empty() {
        return Err(FormatError::Missing(spine.first().map_or(path, |item| item.path.clone())));
    }
    let contents = contents::read(&mut package, &opf, &items);
    let mut chapters: HashMap<&str, Vec<&Entry>> = HashMap::new();
    for entry in &contents {
        chapters.entry(&entry.path).or_default().push(entry);
    }
    let paths: Vec<String> = pages.iter().map(|page| page.path.to_lowercase()).collect();
    let used: Vec<&Entry> = paths.iter().filter_map(|path| chapters.get(path.as_str())).flatten().copied().collect();
    let has_contents = used.len() > 1;
    let deepest = used.iter().map(|entry| entry.depth).max().unwrap_or(0);

    let notes = notes::find(&pages);
    let known: HashSet<&str> = pages.iter().map(|page| page.path.as_str()).collect();
    let mut cover = cover_path(&opf, &items);
    let mut media = Media::default();
    let mut failed = None;
    let mut blocks: Vec<Value> = Vec::new();
    // Chapters can be named like the book.
    let mut has_begun = false;
    let mut titled = false;
    for (number, (page, notes)) in pages.iter().zip(&notes).enumerate() {
        // The words of a note must not go missing with the page it is on.
        let can_go = notes.references.is_empty();
        if can_go && (number < 3 && take_cover(page, &mut cover) || is_contents(page, &known)) {
            continue;
        }
        let mut load = |path: &str| match package.bytes(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                failed.get_or_insert(error);
                None
            }
        };
        let mut reader = Reader::new(page, notes, &mut media, Some(&mut load));
        let mut own = reader.blocks(body(&page.dom));
        if can_go && !has_begun && about.is_title_page(&own) {
            titled = true;
            continue;
        }
        has_begun |= own.iter().map(|block| block_text(block).len()).sum::<usize>() > 2000;
        if has_contents {
            let entries = chapters.get(paths[number].as_str()).into_iter().flatten();
            let mut entries: Vec<(usize, &Entry)> =
                entries.map(|&entry| (reader.anchors.get(&entry.anchor).copied().unwrap_or(0), entry)).collect();
            entries.sort_by_key(|(at, _)| *at);
            contents::begin_chapters(&mut own, &entries, deepest);
        }
        blocks.append(&mut own);
    }
    if let Some(error @ (FormatError::TooLarge | FormatError::Protected)) = failed {
        return Err(error);
    }

    if let Some(path) = cover
        && let Ok(Some(bytes)) = package.bytes(&path)
    {
        let name = url::file_name(&path);
        let mime = crate::book::media_type(&bytes, None, &name);
        let source = ImportedSource::Bytes(bytes);
        media.found.push(ImportedMedia { key: "cover".into(), name, mime, source });
    }
    let author = Some(about.authors.join(", ")).filter(|author| !author.is_empty());
    let found = Imported {
        title: about.titles.first().cloned(),
        signed: author.clone().filter(|_| titled),
        author,
        titled,
        media: media.found,
        ..Imported::default()
    };
    if !has_contents {
        return Ok(outline::split(blocks, found));
    }
    Ok(outline::split_at(blocks, found, deepest))
}

/// The pages in reading order. After them come others that links lead to, which
/// some books keep their notes in.
fn pages(package: &mut Package, spine: &[&Item], items: &[Item]) -> Result<Vec<Page>, FormatError> {
    let mut sheets = Sheets::default();
    let mut pages = Vec::new();
    for item in spine {
        // Books that lack a file they list are common, and open everywhere.
        let Some(text) = package.text(&item.path)? else { continue };
        let dom = Dom::parse(&text, true);
        let sheet = sheets.of(package, &item.path, &dom)?;
        pages.push(Page { path: item.path.clone(), dom, sheet });
    }
    let listed: HashSet<&str> = spine.iter().map(|item| item.path.as_str()).collect();
    let others = items.iter().filter(|item| item.is_page() && !item.is_nav() && !listed.contains(item.path.as_str()));
    let others: Vec<&Item> = others.collect();
    if others.is_empty() {
        return Ok(pages);
    }
    let targets: HashSet<String> = pages.iter().flat_map(targets).collect();
    for item in others.into_iter().filter(|item| targets.contains(&item.path)) {
        if let Ok(Some(text)) = package.text(&item.path) {
            let dom = Dom::parse(&text, true);
            let sheet = sheets.of(package, &item.path, &dom)?;
            pages.push(Page { path: item.path.clone(), dom, sheet });
        }
    }
    Ok(pages)
}

/// The paths that the links of a page lead to.
fn targets(page: &Page) -> Vec<String> {
    let links = page.dom.descendants(Dom::ROOT).filter(|&id| page.dom.name(id) == "a");
    let targets = links.filter_map(|id| page.dom.attr(id, "href")?.split('#').next());
    targets.filter(|target| !target.is_empty()).map(|target| url::join(&page.path, &url::decode(target))).collect()
}

fn body(dom: &Dom) -> Id {
    dom.find(Dom::ROOT, "body").unwrap_or(Dom::ROOT)
}

fn package_path(package: &mut Package) -> Result<String, FormatError> {
    let container = "META-INF/container.xml";
    if let Some(text) = package.text(container)? {
        let root = xml::parse(&text, container)?;
        if let Some(path) = root.find("rootfile").and_then(|file| file.attr("full-path")) {
            return Ok(path);
        }
    }
    let names = package.names();
    names.into_iter().find(|name| name.ends_with(".opf")).ok_or(FormatError::NotEpub)
}

pub(super) struct Item {
    pub id: String,
    pub path: String,
    pub mime: String,
    properties: String,
}

impl Item {
    fn has(&self, property: &str) -> bool {
        self.properties.split(' ').any(|own| own == property)
    }

    /// The table of contents of EPUB 3.
    pub fn is_nav(&self) -> bool {
        self.has("nav")
    }

    fn is_page(&self) -> bool {
        let path = self.path.to_lowercase();
        self.mime.contains("html") || [".html", ".htm", ".xhtml", ".xml"].iter().any(|end| path.ends_with(end))
    }
}

fn manifest(opf: &Element, path: &str) -> Vec<Item> {
    let items = opf.child("manifest").into_iter().flat_map(Element::elements);
    let read = |item: &Element| {
        Some(Item {
            id: item.attr("id")?,
            path: url::join(path, &url::decode(&item.attr("href")?)),
            mime: item.attr("media-type").unwrap_or_default(),
            properties: item.attr("properties").unwrap_or_default(),
        })
    };
    items.filter_map(read).collect()
}

/// The pages of the book in reading order.
fn spine<'a>(opf: &Element, items: &'a [Item]) -> Vec<&'a Item> {
    let refs = opf.child("spine").into_iter().flat_map(Element::elements);
    let ids = refs.filter_map(|item| item.attr("idref"));
    let by_id: HashMap<&str, &Item> = items.iter().map(|item| (item.id.as_str(), item)).collect();
    ids.filter_map(|id| by_id.get(id.as_str()).copied()).filter(|item| item.is_page()).collect()
}

/// Copy protection encrypts the pages. Fonts may be scrambled in any book.
fn refuse_protected(package: &mut Package, spine: &[&Item]) -> Result<(), FormatError> {
    let path = "META-INF/encryption.xml";
    let Some(text) = package.text(path)? else { return Ok(()) };
    let root = xml::parse(&text, path)?;
    for data in root.elements() {
        let target = data.find("CipherReference").and_then(|reference| reference.attr("URI"));
        let target = target.map(|target| url::join("", &url::decode(&target)));
        if spine.iter().any(|item| Some(&item.path) == target.as_ref()) {
            return Err(FormatError::Protected);
        }
    }
    Ok(())
}

/// What a book says about itself.
struct About {
    titles: Vec<String>,
    authors: Vec<String>,
}

impl About {
    fn read(opf: &Element) -> Self {
        let empty = Vec::new;
        let Some(meta) = opf.child("metadata") else {
            return Self { titles: empty(), authors: empty() };
        };
        let named = |name: &'static str| meta.elements().filter(move |child| child.name() == name);
        // EPUB 3 describes an element in others that name its id.
        let refined = |element: &Element, property: &str| {
            let id = format!("#{}", element.attr("id")?);
            let mut found = named("meta").filter(|meta| meta.attr("refines").as_ref() == Some(&id));
            let found = found.find(|meta| meta.attr("property").as_deref() == Some(property));
            found.map(|meta| meta.text().trim().to_owned())
        };
        let text = |element: &Element| collapse(&element.text());
        let mut titles: Vec<&Element> = named("title").collect();
        titles.sort_by_key(|title| refined(title, "title-type").is_none_or(|kind| kind != "main"));
        let is_author = |creator: &&Element| {
            let role = creator.attr("role").or_else(|| refined(creator, "role"));
            role.is_none_or(|role| role == "aut")
        };
        let authors = named("creator").filter(is_author).map(text);
        Self {
            titles: titles.into_iter().map(text).filter(|title| !title.is_empty()).collect(),
            authors: authors.filter(|author| !author.is_empty()).collect(),
        }
    }

    /// Whether a page says only what the book says about itself.
    fn is_title_page(&self, blocks: &[Value]) -> bool {
        let known: Vec<String> = self.titles.iter().chain(&self.authors).map(|t| plain(t)).collect();
        let all_authors = plain(&self.authors.concat());
        let mut texts = blocks.iter().map(|block| (kind(block), plain(&block_text(block))));
        let mut titled = false;
        let fits = texts.all(|(kind, text)| match text.strip_prefix("by").unwrap_or(&text) {
            "" => kind != "figure",
            rest => {
                titled |= self.titles.first().is_some_and(|title| plain(title) == text);
                known.contains(&text) || known.iter().any(|known| known == rest) || text == all_authors
            }
        });
        fits && titled
    }
}

/// Letters and digits only, to compare titles.
fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Style sheets by the paths of their files. Most pages share theirs.
#[derive(Default)]
struct Sheets {
    texts: HashMap<String, String>,
    built: HashMap<Vec<String>, Rc<Sheet>>,
}

impl Sheets {
    fn of(&mut self, package: &mut Package, path: &str, dom: &Dom) -> Result<Rc<Sheet>, FormatError> {
        let links = dom.descendants(Dom::ROOT).filter(|&id| {
            let rel = dom.attr(id, "rel").unwrap_or("");
            dom.name(id) == "link" && rel.split(' ').any(|rel| rel.eq_ignore_ascii_case("stylesheet"))
        });
        let links = links.filter_map(|id| dom.attr(id, "href"));
        let paths: Vec<String> = links.map(|href| url::join(path, &url::decode(href))).collect();
        for path in &paths {
            if !self.texts.contains_key(path) {
                let text = package.text(path)?.unwrap_or_default();
                self.texts.insert(path.clone(), text);
            }
        }
        let own: Vec<String> =
            dom.descendants(Dom::ROOT).filter(|&id| dom.name(id) == "style").map(|id| dom.content(id)).collect();
        if own.is_empty()
            && let Some(sheet) = self.built.get(&paths)
        {
            return Ok(sheet.clone());
        }
        let mut sheet = Sheet::default();
        paths.iter().filter_map(|path| self.texts.get(path)).for_each(|text| sheet.add(text));
        own.iter().for_each(|text| sheet.add(text));
        let sheet = Rc::new(sheet);
        if own.is_empty() {
            self.built.insert(paths, sheet.clone());
        }
        Ok(sheet)
    }
}

fn cover_path(opf: &Element, items: &[Item]) -> Option<String> {
    let old = opf
        .child("metadata")
        .into_iter()
        .flat_map(Element::elements)
        .find(|meta| meta.name() == "meta" && meta.attr("name").as_deref() == Some("cover"));
    let old = old.and_then(|meta| meta.attr("content"));
    let new = items.iter().find(|item| item.has("cover-image"));
    let found = new.or_else(|| items.iter().find(|item| Some(&item.id) == old.as_ref()));
    found.filter(|item| item.mime.starts_with("image/")).map(|item| item.path.clone())
}

/// Whether a page shows only the cover. If the book does not say which picture
/// that is, the page does.
fn take_cover(page: &Page, cover: &mut Option<String>) -> bool {
    let dom = &page.dom;
    let body = body(dom);
    if !dom.content(body).trim().is_empty() {
        return false;
    }
    let mut pictures = dom.descendants(body).filter(|&id| matches!(dom.name(id), "img" | "image"));
    let (Some(picture), None) = (pictures.next(), pictures.next()) else { return false };
    let address = dom.attr(picture, "src").or_else(|| dom.attr(picture, "href"));
    let Some(path) = address.map(|address| url::join(&page.path, &url::decode(address))) else {
        return false;
    };
    let says_so = dom.descendants(Dom::ROOT).any(|id| {
        ["epub:type", "id", "class"]
            .iter()
            .any(|name| dom.attr(id, name).is_some_and(|value| value.to_ascii_lowercase().contains("cover")))
    }) || page.path.to_ascii_lowercase().contains("cover");
    match cover {
        Some(cover) => *cover == path,
        None if says_so => {
            *cover = Some(path);
            true
        }
        None => false,
    }
}

/// Whether a page is a printed table of contents: links to other pages and
/// little else.
fn is_contents(page: &Page, known: &HashSet<&str>) -> bool {
    let dom = &page.dom;
    let is_away = |&id: &Id| {
        let target = dom.attr(id, "href").and_then(|href| href.split('#').next());
        let target = target.filter(|target| !target.is_empty() && dom.name(id) == "a");
        let target = target.map(|target| url::join(&page.path, &url::decode(target)));
        target.is_some_and(|target| target != page.path && known.contains(target.as_str()))
    };
    let length = |id: Id| dom.content(id).split_whitespace().map(str::len).sum::<usize>();
    let links: Vec<usize> = dom.descendants(Dom::ROOT).filter(is_away).map(length).collect();
    let all = length(body(dom));
    links.len() > 2 && links.iter().sum::<usize>() * 10 > all * 7
}
