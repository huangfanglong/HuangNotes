//! DOCX to sections.

use std::collections::{HashMap, HashSet};
use std::mem::take;

use serde_json::{Value, json};

use super::numbering::{Number, Numbering};
use super::package::Package;
use super::styles::{self, Role, Styles};
use super::xml::{self, Element};
use crate::html::url;
use crate::inline::{Line, Look, Marks, Script};
use crate::outline::media::{Media, Show};
use crate::outline::{self, ListItem, ListKind, MAX_NESTING};
use crate::text::block_text;
use crate::{FormatError, Imported, ImportedSource, children, kind, node};

pub(super) fn read(bytes: &[u8]) -> Result<Imported, FormatError> {
    let mut package = open(bytes)?;
    let top = Relations::load(&mut package, "")?;
    let main = top.path("officeDocument").unwrap_or_else(|| "word/document.xml".into());
    let text = package.text(&main)?.ok_or(FormatError::NotDocx)?;
    let document = xml::parse(&text, &main)?;
    let Some(body) = document.child("body") else { return Err(FormatError::NotDocx) };
    if document.find("altChunk").or_else(|| document.find("subDoc")).is_some() {
        return Err(FormatError::Scattered);
    }

    let rels = Relations::load(&mut package, &main)?;
    let core = top.path("core-properties").unwrap_or_else(|| "docProps/core.xml".into());
    let facts = package.text(&core)?;
    let facts = facts.as_deref().and_then(|text| xml::parse(text, &core).ok());
    let fact = |name: &str| facts.as_ref()?.child(name).map(Element::text);
    let (title, author) = (fact("title"), fact("creator"));
    let mut reader = Reader {
        styles: rels.part(&mut package, "styles", Styles::parse)?.unwrap_or_default(),
        numbering: rels.part(&mut package, "numbering", Numbering::parse)?.unwrap_or_default(),
        footnotes: rels.part(&mut package, "footnotes", notes)?.unwrap_or_default(),
        endnotes: rels.part(&mut package, "endnotes", notes)?.unwrap_or_default(),
        comments: rels.part(&mut package, "comments", comments)?.unwrap_or_default(),
        column: column_width(body),
        package,
        rels,
        media: Media::default(),
        fields: Vec::new(),
        open_comments: Vec::new(),
        placed_comments: HashSet::new(),
        author: None,
        titled: false,
        failed: None,
    };
    let blocks = reader.blocks(body, 0);
    if let Some(error) = reader.failed {
        return Err(error);
    }
    let signed = reader.author.map(|line| outline::one_line(&line)).filter(|line| !line.is_empty());
    let author = author.filter(|author| !author.trim().is_empty()).or(signed.clone());
    let found = Imported { title, author, signed, media: reader.media.found, ..Imported::default() };
    Ok(outline::split(blocks, found))
}

fn open(bytes: &[u8]) -> Result<Package<'_>, FormatError> {
    if let Some(package) = Package::open(bytes) {
        return Ok(package);
    }
    // Older documents and those with a password are another kind of container.
    let encrypted: Vec<u8> = "EncryptedPackage".bytes().flat_map(|byte| [byte, 0]).collect();
    let is_container = bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    let locked = is_container && bytes.windows(encrypted.len()).any(|window| window == encrypted);
    Err(if locked { FormatError::Password } else { FormatError::NotDocx })
}

/// What the ids in a part stand for.
struct Relations(HashMap<String, Relation>);

struct Relation {
    /// The last word of the type, such as `image`.
    kind: String,
    /// The path of a part, or an address outside of the file.
    target: String,
    external: bool,
}

impl Relations {
    /// The relations of a part, or of the package itself for an empty path.
    fn load(package: &mut Package, part: &str) -> Result<Self, FormatError> {
        let (folder, file) = part.rsplit_once('/').unwrap_or(("", part));
        let path = url::join("", &format!("{folder}/_rels/{file}.rels"));
        let Some(text) = package.text(&path)? else { return Ok(Self(HashMap::new())) };
        let root = xml::parse(&text, &path)?;
        let entry = |element: &Element| {
            let target = element.attr("Target")?;
            let external = element.attr("TargetMode").as_deref() == Some("External");
            let relation = Relation {
                kind: element.attr("Type")?.rsplit('/').next()?.to_owned(),
                target: if external { target } else { url::join(part, &url::decode(&target)) },
                external,
            };
            Some((element.attr("Id")?, relation))
        };
        Ok(Self(root.elements().filter_map(entry).collect()))
    }

    fn path(&self, kind: &str) -> Option<String> {
        let found = self.0.values().find(|relation| relation.kind == kind && !relation.external);
        found.map(|relation| relation.target.clone())
    }

    /// Reads the part of a kind, if there is one.
    fn part<T>(&self, package: &mut Package, kind: &str, read: fn(&Element) -> T) -> Result<Option<T>, FormatError> {
        let Some(path) = self.path(kind) else { return Ok(None) };
        let Some(text) = package.text(&path)? else { return Ok(None) };
        Ok(Some(read(&xml::parse(&text, &path)?)))
    }
}

/// The texts of footnotes or endnotes by id.
fn notes(root: &Element) -> HashMap<String, String> {
    // The others are the lines that separate notes from the text.
    let real = root.elements().filter(|note| note.attr("type").is_none_or(|kind| kind == "normal"));
    real.filter_map(|note| Some((note.attr("id")?, plain(note).trim().to_owned()))).collect()
}

struct Comment {
    text: String,
    at: i64,
}

fn comments(root: &Element) -> HashMap<String, Comment> {
    let entry = |comment: &Element| {
        let text = plain(comment).trim().to_owned();
        let author = comment.attr("author").filter(|author| !author.trim().is_empty());
        Some((
            comment.attr("id")?,
            Comment {
                text: author.map_or(text.clone(), |author| format!("{}: {text}", author.trim())),
                at: comment.attr("date").and_then(|date| milliseconds(&date)).unwrap_or(0),
            },
        ))
    };
    root.elements().filter_map(entry).collect()
}

/// `2024-05-01T10:20:00Z` as milliseconds since 1970.
fn milliseconds(date: &str) -> Option<i64> {
    let (day, time) = date.split_once('T')?;
    let mut day = day.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (day.next()??, day.next()??, day.next()??);
    if !(1..=12).contains(&month) || !(1900..3000).contains(&year) || !(1..=31).contains(&day) {
        return None;
    }
    let mut time = time.split([':', '.', 'Z', '+', '-']);
    let mut next = || time.next().and_then(|part| part.parse::<i64>().ok()).unwrap_or(0).clamp(0, 60);
    let seconds = (next() * 60 + next()) * 60 + next();
    // Years begin in March here, so that the leap day comes last.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day - 719_469;
    Some((days * 86_400 + seconds) * 1000)
}

/// The text of a note or comment, one line to a paragraph.
fn plain(element: &Element) -> String {
    let mut out = String::new();
    for child in element.elements() {
        match child.name() {
            "t" => out.push_str(&child.text().replace(['\n', '\r'], " ")),
            "tab" => out.push('\t'),
            "br" | "cr" => out.push('\n'),
            "noBreakHyphen" => out.push('\u{2011}'),
            "sym" => out.extend(symbol(child)),
            "del" | "moveFrom" | "pPr" | "rPr" | "Fallback" => {}
            name => {
                out.push_str(&plain(child));
                if name == "p" {
                    out.push('\n');
                }
            }
        }
    }
    out
}

/// Characters from the symbol fonts of Windows that turn up in texts.
fn symbol(element: &Element) -> Option<char> {
    let code = u32::from_str_radix(&element.attr("char")?, 16).ok()?;
    Some(match (code & 0xFF, element.attr("font")?.to_lowercase().as_str()) {
        (0x4A, "wingdings") => '☺',
        (0x4B, "wingdings") => '😐',
        (0x4C, "wingdings") => '☹',
        (0xDF, "wingdings") => '←',
        (0xE0 | 0xE8, "wingdings") => '→',
        (0xF3, "wingdings") => '↔',
        (0xFC, "wingdings") => '✓',
        (0xFB, "wingdings") => '✗',
        (0xA7, "wingdings") => '▪',
        (0x6C, "wingdings") => '●',
        (0xB7, "symbol") => '•',
        (0xAE, "symbol") => '→',
        (0xAC, "symbol") => '←',
        // Anything else outside of the private area is an ordinary character.
        _ => char::from_u32(code).filter(|_| !(0xE000..0xF900).contains(&code))?,
    })
}

/// Width of the text on a page, in the units of pictures.
fn column_width(body: &Element) -> i64 {
    let value = |element: Option<&Element>, name: &str| element?.attr(name)?.parse::<i64>().ok();
    let section = body.child("sectPr");
    let margins = section.and_then(|section| section.child("pgMar"));
    let width = value(section.and_then(|section| section.child("pgSz")), "w").unwrap_or(12_240);
    let side = |name: &str| value(margins, name).unwrap_or(1440).clamp(0, 20_000);
    (width.clamp(0, 60_000) - side("left") - side("right")).clamp(1000, 40_000) * 635
}

/// A run of blocks being filled: the document, a cell, a text box.
#[derive(Default)]
struct Flow<'d> {
    blocks: Vec<Value>,
    items: Vec<ListItem>,
    /// The paragraph being read. It stays open when its end was deleted.
    open: Paragraph<'d>,
}

#[derive(Default)]
struct Paragraph<'d> {
    line: Line,
    /// Blocks that are finished: text before a picture, and the picture.
    done: Vec<Value>,
    /// Pictures that text flows around. They go before the paragraph.
    beside: Vec<Value>,
    boxes: Vec<&'d Element<'d>>,
    /// It holds a page break or a text box, so it is not a blank line.
    in_use: bool,
}

impl Paragraph<'_> {
    fn has_content(&self) -> bool {
        !(self.line.is_empty() && self.done.is_empty() && self.beside.is_empty() && self.boxes.is_empty())
    }

    /// Ends the text read so far as a block.
    fn split(&mut self, cx: &Context, label: Option<&str>) {
        let mut content = match cx.role {
            Role::Code => self.line.take_raw(),
            _ => self.line.take(),
        };
        if let Role::Heading(level) = cx.role {
            if let Some(label) = label {
                let text = block_text(&node("paragraph", None, content.clone()));
                let gap = if text.is_empty() { "" } else { outline::gap(label) };
                content.insert(0, json!({ "type": "text", "text": format!("{label}{gap}") }));
            }
            // Pictures in a heading go below it.
            if !content.is_empty() {
                self.done.insert(0, outline::heading(level, content));
            }
            return;
        }
        if content.is_empty() {
            return;
        }
        self.done.push(match cx.role {
            Role::Title => outline::heading(0, content),
            Role::Code => {
                let text = block_text(&node("paragraph", None, content));
                let content = vec![json!({ "type": "text", "text": text })];
                node("codeBlock", Some(json!({ "language": null })), content)
            }
            _ => {
                let align = cx.align.filter(|align| *align != "left");
                node("paragraph", align.map(|align| json!({ "textAlign": align })), content)
            }
        });
    }
}

impl Flow<'_> {
    fn push(&mut self, block: Value) {
        self.end_list();
        self.blocks.push(block);
    }

    fn end_list(&mut self) {
        self.blocks.extend(outline::lists(take(&mut self.items)));
    }
}

/// What the runs of a paragraph have in common.
#[derive(Clone, Default)]
struct Context {
    role: Role,
    align: Option<&'static str>,
    look: Look,
    link: Option<String>,
}

/// `HYPERLINK "https://…"` and the text it shows.
struct Field {
    code: String,
    shows: bool,
}

struct Reader<'a> {
    package: Package<'a>,
    rels: Relations,
    styles: Styles,
    numbering: Numbering,
    footnotes: HashMap<String, String>,
    endnotes: HashMap<String, String>,
    comments: HashMap<String, Comment>,
    media: Media,
    column: i64,
    fields: Vec<Field>,
    /// Comments whose text is being read, and those that are on some text.
    open_comments: Vec<String>,
    placed_comments: HashSet<String>,
    author: Option<String>,
    /// A chapter has begun.
    titled: bool,
    /// Text that could not be read must not go missing without a word.
    failed: Option<FormatError>,
}

impl Reader<'_> {
    /// The blocks inside an element.
    fn blocks<'d>(&mut self, element: &'d Element<'d>, nesting: usize) -> Vec<Value> {
        let mut flow = Flow::default();
        for child in element.elements() {
            self.block(child, &mut flow, nesting);
        }
        if flow.open.has_content() {
            self.end_paragraph(&Context::default(), None, &mut flow, nesting);
        }
        flow.end_list();
        flow.blocks
    }

    fn block<'d>(&mut self, element: &'d Element<'d>, flow: &mut Flow<'d>, nesting: usize) {
        match element.name() {
            "p" => self.paragraph(element, flow, nesting),
            "tbl" => self.table(element, flow, nesting),
            "del" | "moveFrom" => self.pass_over(element),
            "sdt" if is_contents(element) => {}
            "sdt" => {
                for child in element.child("sdtContent").into_iter().flat_map(Element::elements) {
                    self.block(child, flow, nesting);
                }
            }
            "commentRangeStart" | "commentRangeEnd" => self.comment_range(element),
            "ins" | "moveTo" | "customXml" | "smartTag" | "AlternateContent" | "Choice" => {
                for child in element.elements() {
                    self.block(child, flow, nesting);
                }
            }
            _ => {}
        }
    }

    fn paragraph<'d>(&mut self, element: &'d Element<'d>, flow: &mut Flow<'d>, nesting: usize) {
        let props = element.child("pPr");
        let style = self.styles.paragraph(props);
        if style.role == Role::Skipped {
            return;
        }
        let cx = Context { role: style.role, align: style.align, look: style.look, link: None };
        self.inline(element, &cx, &mut flow.open);
        // The code of a field ends with its paragraph, whatever a file says.
        // Otherwise all text after it would count as code.
        self.fields.retain(|field| field.shows);
        // The end of a section stands in a paragraph of its own.
        flow.open.in_use |= props.is_some_and(|props| props.child("sectPr").is_some());
        let mark = props.and_then(|props| props.child("rPr"));
        if mark.is_some_and(|mark| mark.child("del").or(mark.child("moveFrom")).is_some()) {
            // With its end deleted the paragraph runs on into the next one.
            return;
        }
        let list = style.list.as_ref().filter(|id| *id != "0");
        let number = list.and_then(|id| {
            let own = props.and_then(|props| props.child("pStyle")).and_then(|s| s.attr("val"));
            let level = style.level.unwrap_or_else(|| self.numbering.level_of(id, own.as_deref())).min(8);
            self.numbering.count(id, level).map(|number| (level, number))
        });
        self.end_paragraph(&cx, number, flow, nesting);
    }

    fn end_paragraph(&mut self, cx: &Context, number: Option<(usize, Number)>, flow: &mut Flow, nesting: usize) {
        let label = number.as_ref().filter(|(_, number)| !number.is_bullet).map(|(_, n)| &*n.label);
        let mut open = take(&mut flow.open);
        open.split(cx, label);
        for picture in open.beside {
            flow.push(picture);
        }
        let blocks = open.done;
        match (cx.role, number) {
            (Role::Body, Some((level, number))) => {
                let kind = match number.is_bullet {
                    true => ListKind::Bullet,
                    false => ListKind::Ordered(u64::try_from(number.value).ok()),
                };
                flow.items.push(ListItem { level, kind, content: blocks });
            }
            (Role::Continued, _) if !flow.items.is_empty() => {
                if let Some(item) = flow.items.last_mut() {
                    item.content.extend(blocks);
                }
            }
            (Role::Body, None) if is_task(&blocks) => {
                let mut content = blocks;
                let checked = outline::take_box(&mut content).unwrap_or(false);
                flow.items.push(ListItem { level: 0, kind: ListKind::Task(checked), content });
            }
            (role, _) => {
                if blocks.is_empty() && !open.in_use {
                    self.blank_line(role, flow);
                }
                for block in blocks {
                    self.place(role, block, flow);
                }
            }
        }
        for text_box in open.boxes {
            for block in self.blocks(text_box, nesting + 1) {
                if !outline::is_blank(&block) {
                    flow.push(block);
                }
            }
        }
    }

    fn blank_line(&mut self, role: Role, flow: &mut Flow) {
        if role == Role::SceneBreak {
            return flow.push(outline::scene_break());
        }
        let code = flow.blocks.last_mut().filter(|last| role == Role::Code && kind(last) == "codeBlock");
        if let Some(Value::String(text)) = code.and_then(|code| code.pointer_mut("/content/0/text")) {
            text.push('\n');
        } else {
            flow.push(node("paragraph", None, Vec::new()));
        }
    }

    /// Adds a finished block of a paragraph with a certain role.
    fn place(&mut self, role: Role, block: Value, flow: &mut Flow) {
        let is_text = kind(&block) == "paragraph";
        match role {
            Role::Heading(_) => self.titled = true,
            Role::Author if is_text && !self.titled => {
                self.author.get_or_insert_with(|| block_text(&block));
                return;
            }
            Role::SceneBreak if is_text => return flow.push(outline::scene_break()),
            _ => {}
        }
        flow.end_list();
        let before = flow.blocks.last().map_or("", |last| kind(last)).to_owned();
        match (role, before.as_str(), flow.blocks.last_mut()) {
            (Role::Caption, "figure", Some(figure)) if is_text && children(figure).is_empty() => {
                figure["content"] = children(&block).into();
            }
            (Role::Quote, "blockquote", Some(quote)) => {
                let inner = children(quote).iter().cloned().chain([block]).collect::<Vec<_>>();
                quote["content"] = inner.into();
            }
            (Role::Quote, ..) => flow.blocks.push(node("blockquote", None, vec![block])),
            (Role::Code, "codeBlock", Some(code)) => {
                let text = format!("{}\n{}", block_text(code), block_text(&block));
                code["content"] = json!([{ "type": "text", "text": text }]);
            }
            _ => flow.blocks.push(block),
        }
    }

    /// Reads the runs in an element.
    fn inline<'d>(&mut self, element: &'d Element<'d>, cx: &Context, open: &mut Paragraph<'d>) {
        for child in element.elements() {
            match child.name() {
                "r" => self.run(child, cx, open),
                "hyperlink" => {
                    let target = child.attr("id").and_then(|id| self.rels.0.get(&id));
                    let link = target.and_then(|target| url::link(&target.target, None));
                    self.inline(child, &Context { link: link.or(cx.link.clone()), ..cx.clone() }, open);
                }
                "commentRangeStart" | "commentRangeEnd" => self.comment_range(child),
                "del" | "moveFrom" => self.pass_over(child),
                // The words "Click here to enter text".
                "sdt" if child.child("sdtPr").is_some_and(|p| p.child("showingPlcHdr").is_some()) => {}
                "oMath" | "oMathPara" => {
                    let text = plain(child).replace('\n', "");
                    self.text(&text, &Marks { italic: true, ..Marks::default() }, open);
                }
                "ins" | "moveTo" | "sdt" | "sdtContent" | "smartTag" | "customXml" | "fldSimple" | "dir" | "bdo"
                | "AlternateContent" | "Choice" => self.inline(child, cx, open),
                _ => {}
            }
        }
    }

    fn run<'d>(&mut self, run: &'d Element<'d>, cx: &Context, open: &mut Paragraph<'d>) {
        let marks = self.marks(run.child("rPr"), cx);
        // A note can bring its own sign, which stands in the same run.
        let mut own_sign = false;
        for child in run.elements() {
            let in_code = self.fields.iter().any(|field| !field.shows);
            let marks = marks.as_ref().filter(|_| !in_code);
            match (child.name(), marks) {
                ("fldChar", _) => match child.attr("fldCharType").as_deref() {
                    Some("begin") => self.fields.push(Field { code: String::new(), shows: false }),
                    Some("separate") => {
                        if let Some(field) = self.fields.last_mut() {
                            field.shows = true;
                        }
                    }
                    _ => {
                        self.fields.pop();
                    }
                },
                ("instrText", _) => {
                    if let Some(field) = self.fields.last_mut().filter(|field| !field.shows) {
                        field.code.push_str(&child.text());
                    }
                }
                ("commentReference", _) => self.comment_reference(child, open),
                ("drawing" | "pict" | "object" | "AlternateContent", Some(_)) => {
                    self.graphics(child, cx, open);
                }
                ("t", Some(marks)) if !own_sign => {
                    self.text(&child.text().replace(['\n', '\r', '\t'], " "), marks, open);
                }
                ("tab" | "ptab", Some(marks)) => self.text("\t", marks, open),
                ("noBreakHyphen", Some(marks)) => self.text("\u{2011}", marks, open),
                ("sym", Some(marks)) => {
                    let symbol = symbol(child).map(String::from).unwrap_or_default();
                    self.text(&symbol, marks, open);
                }
                ("br", _) if matches!(child.attr("type").as_deref(), Some("page" | "column")) => {
                    open.in_use = true;
                }
                ("br" | "cr", Some(_)) => open.line.hard_break(),
                (name @ ("footnoteReference" | "endnoteReference"), Some(_)) => {
                    let id = child.attr("id").unwrap_or_default();
                    let notes = if name == "endnoteReference" { &self.endnotes } else { &self.footnotes };
                    if let Some(text) = notes.get(&id).filter(|text| !text.is_empty()) {
                        open.line.footnote(text);
                    }
                    own_sign = child.attr("customMarkFollows").is_some_and(|v| v != "0" && v != "false");
                }
                ("ruby", Some(marks)) => {
                    let mut reading = String::new();
                    if let Some(rt) = child.child("rt") {
                        reading = plain(rt).trim().to_owned();
                    }
                    for run in child.child("rubyBase").into_iter().flat_map(Element::elements) {
                        let text = plain(run);
                        let marks = Marks { ruby: Some(reading.clone()), ..marks.clone() };
                        self.text(&text, &marks, open);
                    }
                }
                _ => {}
            }
        }
    }

    fn text(&mut self, text: &str, marks: &Marks, open: &mut Paragraph) {
        if text.is_empty() {
            return;
        }
        let comment = self.comment();
        open.line.text(text, &Marks { comment, ..marks.clone() });
        self.placed_comments.extend(self.open_comments.iter().cloned());
    }

    /// The marks of a run. `None` for hidden text.
    fn marks(&self, props: Option<&Element>, cx: &Context) -> Option<Marks> {
        let own = props.map(styles::look).unwrap_or_default();
        let style = props.and_then(|props| props.child("rStyle")).and_then(|style| style.attr("val"));
        let style = style.map(|id| self.styles.run(&id)).unwrap_or_default();
        if props.and_then(|props| props.child("vanish")).is_some_and(styles::is_on) {
            return None;
        }
        // Emphasis inside emphasis stands upright: when the styles of both
        // paragraph and run turn a property on, it is off.
        let toggle = |own: Option<bool>, run: Option<bool>, paragraph: Option<bool>| {
            own.unwrap_or(run.unwrap_or(false) != paragraph.unwrap_or(false))
        };
        let mut look = cx.look.clone();
        look.cover(&style);
        look.cover(&own);
        let link = self.fields.iter().rev().find_map(Field::link).or_else(|| cx.link.clone());
        let is_title = matches!(cx.role, Role::Heading(_) | Role::Title);
        Some(Marks {
            bold: toggle(own.bold, style.bold, cx.look.bold) && !is_title,
            italic: toggle(own.italic, style.italic, cx.look.italic),
            strike: toggle(own.strike, style.strike, cx.look.strike),
            underline: look.underline == Some(true) && link.is_none(),
            code: look.code == Some(true),
            script: look.script.filter(|script| *script != Script::Normal),
            highlight: look.highlight.flatten(),
            link,
            comment: None,
            ruby: None,
        })
    }

    /// Leaves out deleted text. A comment can begin or end inside it.
    fn pass_over(&mut self, element: &Element) {
        for child in element.elements() {
            match child.name() {
                "commentRangeStart" | "commentRangeEnd" => self.comment_range(child),
                _ => self.pass_over(child),
            }
        }
    }

    fn comment_range(&mut self, element: &Element) {
        let Some(id) = element.attr("id") else { return };
        if element.name() == "commentRangeEnd" {
            self.open_comments.retain(|open| *open != id);
        } else if self.comments.contains_key(&id) {
            self.open_comments.push(id);
        }
    }

    /// The sign of a comment comes right after the text it covers. If it covers
    /// none, it goes on the text before it.
    fn comment_reference(&mut self, element: &Element, open: &mut Paragraph) {
        let Some(id) = element.attr("id").filter(|id| self.comments.contains_key(id)) else { return };
        self.open_comments.retain(|open| *open != id);
        if self.placed_comments.contains(&id) {
            return;
        }
        let others = std::mem::replace(&mut self.open_comments, vec![id.clone()]);
        if let Some(comment) = self.comment()
            && open.line.comment(comment)
        {
            self.placed_comments.insert(id);
        }
        self.open_comments = others;
    }

    /// The attributes of the comments on the current text, as one. A thread
    /// of answers covers the same words, and text can have only one comment.
    fn comment(&self) -> Option<Value> {
        let open = self.open_comments.iter().filter_map(|id| Some((id, self.comments.get(id)?)));
        let (ids, open): (Vec<_>, Vec<&Comment>) = open.unzip();
        let at = open.iter().map(|comment| comment.at).min()?;
        let texts: Vec<&str> = open.iter().map(|comment| comment.text.as_str()).collect();
        let ids: Vec<&str> = ids.into_iter().map(String::as_str).collect();
        Some(json!({ "id": format!("docx-{at}-{}", ids.join("-")), "text": texts.join("\n"), "at": at }))
    }

    /// Takes in the pictures and text boxes of a drawing.
    fn graphics<'d>(&mut self, element: &'d Element<'d>, cx: &Context, open: &mut Paragraph<'d>) {
        let mut found = Vec::new();
        collect(element, &mut found);
        for graphic in found {
            open.in_use = true;
            if graphic.name() == "txbxContent" {
                open.boxes.push(graphic);
                continue;
            }
            let id = ["embed", "link", "id", "href"].iter().find_map(|name| graphic.attr(name));
            let Some(index) = id.and_then(|id| self.file(&id)) else { continue };
            let figure = self.figure(element, index);
            let floats = element.find("anchor").is_some() || element.name() == "anchor";
            let is_heading = matches!(cx.role, Role::Heading(_));
            if floats && !is_heading {
                open.beside.push(figure);
            } else {
                if !is_heading {
                    open.split(cx, None);
                }
                open.done.push(figure);
            }
        }
    }

    fn figure(&self, drawing: &Element, index: usize) -> Value {
        let info = drawing.find("docPr");
        let alt = info.and_then(|info| info.attr("descr")).or_else(|| drawing.find("shape")?.attr("alt"));
        let width = drawing.find("extent").and_then(|extent| extent.attr("cx")?.parse::<i64>().ok());
        let is_small = width.is_some_and(|width| width < self.column * 45 / 100);
        let side = drawing.find("anchor").and_then(|anchor| anchor.child("positionH"));
        let side = side.and_then(|side| side.child("align")).map(Element::text);
        let float = ["left", "right"].into_iter().find(|&name| side.as_deref() == Some(name));
        let show = Show {
            alt: alt.as_deref().unwrap_or("").trim(),
            size: if is_small { "small" } else { "column" },
            float: float.filter(|_| is_small).unwrap_or("none"),
            ..Show::default()
        };
        self.media.figure(index, &show, Vec::new())
    }

    /// Registers the picture a relation leads to.
    fn file(&mut self, id: &str) -> Option<usize> {
        let relation = self.rels.0.get(id)?;
        let name = url::file_name(&relation.target);
        if relation.external {
            let address = url::media(&relation.target, None).filter(|a| a.contains("://"))?;
            return self.media.add(&address, || Some((ImportedSource::Url(address.clone()), None, name)));
        }
        let (package, failed) = (&mut self.package, &mut self.failed);
        self.media.add(&relation.target, || match package.bytes(&relation.target) {
            Ok(bytes) => Some((ImportedSource::Bytes(bytes?), None, name)),
            Err(error @ FormatError::TooLarge) => {
                *failed = Some(error);
                None
            }
            Err(_) => None,
        })
    }

    fn table<'d>(&mut self, table: &'d Element<'d>, flow: &mut Flow<'d>, nesting: usize) {
        let mut rows: Vec<Vec<Value>> = Vec::new();
        // Where in `rows` the cell is that reaches down in a column.
        let mut reaching: HashMap<u64, (usize, usize)> = HashMap::new();
        for row in inside(table, "tr") {
            let props = row.child("trPr");
            let has = |name: &str| props.is_some_and(|props| props.child(name).is_some_and(styles::is_on));
            if has("del") {
                self.pass_over(row);
                continue;
            }
            let skipped = props.and_then(|props| props.child("gridBefore")).and_then(number);
            let mut column = skipped.unwrap_or(0).min(100);
            let mut cells: Vec<Value> = Vec::new();
            let mut above: Vec<(usize, usize)> = Vec::new();
            for cell in inside(row, "tc") {
                let props = cell.child("tcPr");
                let prop = |name: &str| props.and_then(|props| props.child(name));
                let span = prop("gridSpan").and_then(number).unwrap_or(1).clamp(1, 100);
                let at = column;
                column += span;
                let merge = prop("vMerge").map(|merge| merge.attr("val").unwrap_or_default());
                if merge.as_deref().is_some_and(|merge| merge != "restart")
                    && let Some(&cell) = reaching.get(&at)
                {
                    above.push(cell);
                    continue;
                }
                reaching.remove(&at);
                if merge.is_some() {
                    reaching.insert(at, (rows.len(), cells.len()));
                }
                let mut blocks = self.blocks(cell, nesting + 1);
                if blocks.is_empty() {
                    blocks.push(node("paragraph", None, Vec::new()));
                }
                let attrs = json!({ "colspan": span, "rowspan": 1, "colwidth": null });
                let kind = if has("tblHeader") { "tableHeader" } else { "tableCell" };
                cells.push(node(kind, Some(attrs), blocks));
            }
            if cells.is_empty() {
                continue;
            }
            for (row, cell) in above {
                let attrs = &mut rows[row][cell]["attrs"];
                attrs["rowspan"] = (attrs["rowspan"].as_u64().unwrap_or(1) + 1).into();
            }
            rows.push(cells);
        }
        if nesting >= MAX_NESTING {
            let cells = rows.iter().flatten();
            return cells.flat_map(children).for_each(|block| flow.push(block.clone()));
        }
        if !rows.is_empty() {
            let rows = rows.into_iter().map(|cells| node("tableRow", None, cells)).collect();
            flow.push(node("table", None, rows));
        }
    }
}

impl Field {
    fn link(&self) -> Option<String> {
        let rest = self.code.trim_start().strip_prefix("HYPERLINK")?.trim_start();
        let address = rest.strip_prefix('"')?.split('"').next()?;
        url::link(address, None)
    }
}

fn is_task(blocks: &[Value]) -> bool {
    blocks.first().is_some_and(|block| outline::take_box(&mut [block.clone()]).is_some())
}

/// Whether a content control holds the table of contents.
fn is_contents(control: &Element) -> bool {
    let gallery = control.child("sdtPr").and_then(|props| props.find("docPartGallery"));
    gallery.and_then(|gallery| gallery.attr("val")).as_deref() == Some("Table of Contents")
}

fn number(element: &Element) -> Option<u64> {
    element.attr("val")?.parse().ok()
}

/// Rows of a table or cells of a row, also those in wrappers.
fn inside<'d>(element: &'d Element<'d>, name: &str) -> Vec<&'d Element<'d>> {
    let mut out = Vec::new();
    for child in element.elements() {
        match child.name() {
            own if own == name => out.push(child),
            "sdt" | "sdtContent" | "customXml" | "ins" => out.extend(inside(child, name)),
            _ => {}
        }
    }
    out
}

/// The pictures and text boxes in a drawing. Newer drawings come with an older
/// copy of themselves, which counts only when the newer one has nothing.
fn collect<'d>(element: &'d Element<'d>, out: &mut Vec<&'d Element<'d>>) {
    match element.name() {
        "blip" | "imagedata" | "txbxContent" => out.push(element),
        "AlternateContent" => {
            let before = out.len();
            for choice in element.elements() {
                if out.len() == before {
                    choice.elements().for_each(|inner| collect(inner, out));
                }
            }
        }
        _ => element.elements().for_each(|inner| collect(inner, out)),
    }
}
