//! What styles say about paragraphs and runs.

use std::collections::HashMap;

use super::xml::Element;
use crate::html;
use crate::inline::{Look, Marker, Script};

/// What a paragraph is, going by the name of its style.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Role {
    #[default]
    Body,
    Title,
    Heading(i64),
    Quote,
    Caption,
    Code,
    SceneBreak,
    Author,
    /// Goes on with the list entry before it.
    Continued,
    /// Written by Word and not by the author: tables of contents.
    Skipped,
}

/// Styles and what they build on, resolved for one paragraph.
#[derive(Clone, Debug, Default)]
pub(super) struct Resolved {
    pub role: Role,
    pub look: Look,
    pub align: Option<&'static str>,
    /// Id of the list it is in, and the level there.
    pub list: Option<String>,
    pub level: Option<usize>,
}

#[derive(Default)]
pub(super) struct Styles {
    styles: HashMap<String, Style>,
    /// The style of paragraphs that name none.
    usual: Option<String>,
}

#[derive(Default)]
struct Style {
    based_on: Option<String>,
    role: Option<Role>,
    look: Look,
    align: Option<&'static str>,
    list: Option<String>,
    level: Option<usize>,
}

impl Styles {
    pub fn parse(root: &Element) -> Self {
        let mut out = Self::default();
        for style in root.elements().filter(|element| element.name() == "style") {
            let Some(id) = style.attr("styleId") else { continue };
            let is_paragraph = style.attr("type").as_deref() == Some("paragraph");
            if is_paragraph && style.attr("default").is_some_and(|value| is_true(&value)) {
                out.usual = Some(id.clone());
            }
            let value = |name: &str| style.child(name).and_then(|child| child.attr("val"));
            let name = value("name").unwrap_or_else(|| id.clone()).to_lowercase();
            let props = style.child("pPr");
            let outline = props.and_then(heading_level);
            let mut look = style.child("rPr").map(look).unwrap_or_default();
            look.code = is_code(&name).then_some(true);
            if name.contains("hyperlink") || name == "internet link" {
                look.underline = None;
            }
            out.styles.insert(
                id,
                Style {
                    based_on: value("basedOn"),
                    role: role(&name).or(outline).filter(|_| is_paragraph),
                    look,
                    align: props.and_then(align),
                    list: props.and_then(|props| list(props, "numId")),
                    level: props.and_then(|props| list(props, "ilvl")?.parse().ok()),
                },
            );
        }
        out
    }

    /// Everything a paragraph gets from its style. `props` is its `pPr`.
    pub fn paragraph(&self, props: Option<&Element>) -> Resolved {
        let own = props.and_then(|props| props.child("pStyle")).and_then(|style| style.attr("val"));
        let mut out = Resolved::default();
        // Some programs name a style of Word and do not describe it.
        let mut role = own.as_ref().filter(|id| !self.styles.contains_key(*id)).and_then(|id| named(id));
        let own = own.filter(|id| self.styles.contains_key(id)).or_else(|| self.usual.clone());
        for style in self.chain(own.as_deref()) {
            out.look.cover(&style.look);
            out.align = style.align.or(out.align);
            out.list = style.list.clone().or(out.list);
            out.level = style.level.or(out.level);
            role = style.role.or(role);
        }
        if let Some(props) = props {
            // A level given to the paragraph itself, and 10 is for plain text.
            match props.child("outlineLvl") {
                Some(_) if matches!(role, None | Some(Role::Heading(_))) => role = heading_level(props),
                _ => {}
            }
            out.align = align(props).or(out.align);
            out.list = list(props, "numId").or(out.list);
            out.level = list(props, "ilvl").and_then(|level| level.parse().ok()).or(out.level);
        }
        out.role = role.unwrap_or_default();
        if out.role != Role::Body && out.role != Role::Continued {
            // How titles and quotes look is for the style of the book to say.
            out.look = Look::default();
        }
        out
    }

    pub fn run(&self, id: &str) -> Look {
        let mut out = Look::default();
        for style in self.chain(Some(id)) {
            out.cover(&style.look);
        }
        out
    }

    /// A style and those it builds on, the most general first.
    fn chain(&self, id: Option<&str>) -> Vec<&Style> {
        let mut out = Vec::new();
        let mut next = id;
        while let Some(style) = next.and_then(|id| self.styles.get(id)) {
            out.push(style);
            // A chain that long is a circle.
            next = style.based_on.as_deref().filter(|_| out.len() < 30);
        }
        out.reverse();
        out
    }
}

/// What an id such as `Heading1` says.
fn named(id: &str) -> Option<Role> {
    let id = id.to_lowercase();
    let word = id.trim_end_matches(|c: char| c.is_ascii_digit());
    role(format!("{word} {}", &id[word.len()..]).trim_end())
}

/// Word keeps the English names of its own styles in every language.
fn role(name: &str) -> Option<Role> {
    if let Some(level) = name.strip_prefix("heading ") {
        return level.trim().parse().ok().filter(|level| (1..=9).contains(level)).map(Role::Heading);
    }
    if name.starts_with("list continue") {
        return Some(Role::Continued);
    }
    if name.starts_with("toc ") || name.starts_with("contents ") {
        return Some(Role::Skipped);
    }
    Some(match name {
        "title" => Role::Title,
        "quote" | "intense quote" | "block text" | "block quotation" | "blockquote" => Role::Quote,
        "caption" | "image caption" => Role::Caption,
        "html preformatted" | "source code" | "code block" => Role::Code,
        "scene break" => Role::SceneBreak,
        "author" => Role::Author,
        // The last three are how this program names what only paper needs.
        "table of figures" | "word count" | "table gap" | "page space" => Role::Skipped,
        _ => return None,
    })
}

fn is_code(name: &str) -> bool {
    matches!(name, "html code" | "verbatim char" | "code" | "code char" | "inline code")
}

/// 0 stands for the first level, 9 for none.
fn heading_level(props: &Element) -> Option<Role> {
    let level: i64 = props.child("outlineLvl")?.attr("val")?.parse().ok()?;
    (0..9).contains(&level).then_some(Role::Heading(level + 1))
}

fn align(props: &Element) -> Option<&'static str> {
    match props.child("jc")?.attr("val")?.as_str() {
        "left" | "start" => Some("left"),
        "center" => Some("center"),
        "right" | "end" => Some("right"),
        "both" | "distribute" => Some("justify"),
        _ => None,
    }
}

fn list(props: &Element, field: &str) -> Option<String> {
    props.child("numPr")?.child(field)?.attr("val")
}

fn is_true(value: &str) -> bool {
    !matches!(value, "0" | "false" | "off" | "none")
}

/// A property that is there is on unless it says otherwise.
pub(super) fn is_on(element: &Element) -> bool {
    element.attr("val").is_none_or(|value| is_true(&value))
}

/// Formatting in an `rPr`.
pub(super) fn look(props: &Element) -> Look {
    let flag = |name: &str| props.child(name).map(is_on);
    let value = |name: &str| props.child(name).and_then(|child| child.attr("val"));
    let shade = props.child("shd").and_then(|shade| shade.attr("fill"));
    let shade = shade.and_then(|fill| html::highlight(&format!("#{fill}").to_lowercase()));
    let highlight = value("highlight").map(|name| highlight(&name));
    Look {
        bold: flag("b"),
        italic: flag("i"),
        underline: flag("u"),
        strike: flag("strike").or(flag("dstrike")),
        code: None,
        script: value("vertAlign").map(|value| match value.as_str() {
            "superscript" => Script::Super,
            "subscript" => Script::Sub,
            _ => Script::Normal,
        }),
        highlight: highlight.or(shade.map(Some)),
    }
}

/// Word's own highlighter has fixed colours. "none" takes them off.
fn highlight(name: &str) -> Option<Marker> {
    Some(match name {
        "yellow" | "darkYellow" => Marker::Sand,
        "cyan" | "darkCyan" | "blue" | "darkBlue" => Marker::Blue,
        "magenta" | "darkMagenta" | "red" | "darkRed" => Marker::Rose,
        "green" | "darkGreen" | "lightGray" | "darkGray" => Marker::Sage,
        _ => return None,
    })
}
