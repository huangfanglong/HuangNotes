//! Inline content: comparable tokens for merging and comparing, lines that
//! importers put together, and nested spans for exporters.

use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

use crate::html::highlight;
use crate::{attr, canonical, children, kind};

/// A word, a run of spaces, a punctuation mark, or an inline node.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Token {
    pub text: String,
    /// Canonical JSON of the marks, or of the whole node when `text` is empty.
    pub marks: String,
}

pub(crate) fn tokens(block: &Value) -> Vec<Token> {
    let mut out = Vec::new();
    for child in children(block) {
        if kind(child) != "text" {
            out.push(Token { text: String::new(), marks: canonical(child) });
            continue;
        }
        let marks = child.get("marks").map_or_else(String::new, canonical);
        for piece in split(child["text"].as_str().unwrap_or("")) {
            out.push(Token { text: piece.to_owned(), marks: marks.clone() });
        }
    }
    out
}

pub(crate) fn split(text: &str) -> Vec<&str> {
    #[derive(PartialEq, Clone, Copy)]
    enum Class {
        Word,
        Space,
        Single,
    }
    let class = |c: char| {
        if crate::text::is_cjk(c) {
            Class::Single
        } else if c.is_alphanumeric() || matches!(c as u32, 0x0300..=0x036F) {
            Class::Word
        } else if c.is_whitespace() {
            Class::Space
        } else {
            Class::Single
        }
    };
    let mut out = Vec::new();
    let mut start = 0;
    let mut last: Option<Class> = None;
    for (at, c) in text.char_indices() {
        let now = class(c);
        if let Some(before) = last
            && (before != now || now == Class::Single)
        {
            out.push(&text[start..at]);
            start = at;
        }
        last = Some(now);
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Rebuilds inline content, joining neighbours with equal marks.
pub(crate) fn untokenize<'a>(tokens: impl IntoIterator<Item = &'a Token>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut last: Option<&str> = None;
    for token in tokens {
        if token.text.is_empty() {
            out.extend(serde_json::from_str::<Value>(&token.marks).ok());
            last = None;
            continue;
        }
        if last == Some(token.marks.as_str())
            && let Some(Value::String(text)) = out.last_mut().and_then(|n| n.get_mut("text"))
        {
            text.push_str(&token.text);
            continue;
        }
        let mut node = json!({ "type": "text", "text": token.text });
        if let Ok(marks) = serde_json::from_str::<Value>(&token.marks) {
            node["marks"] = marks;
        }
        out.push(node);
        last = Some(&token.marks);
    }
    out
}

/// Sub- or superscript.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Script {
    Normal,
    Sub,
    Super,
}

/// One of the four markers of the editor. Texts store its number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Marker {
    #[default]
    Sage,
    Blue,
    Rose,
    Sand,
}

impl Marker {
    /// The marker of a `highlight` mark. Older imports stored colours, and the
    /// first marker stands in for whatever says nothing.
    pub fn of(mark: &Value) -> Self {
        let color = attr(mark, "color").as_str().unwrap_or("");
        Self::numbered(color).or_else(|| highlight(&color.to_ascii_lowercase())).unwrap_or_default()
    }

    pub fn numbered(number: &str) -> Option<Self> {
        [Self::Sage, Self::Blue, Self::Rose, Self::Sand].into_iter().find(|marker| marker.number() == number)
    }

    pub fn number(self) -> &'static str {
        match self {
            Self::Sage => "1",
            Self::Blue => "2",
            Self::Rose => "3",
            Self::Sand => "4",
        }
    }

    /// Its colour in files. The editor has others for its light and dark themes.
    pub fn color(self) -> &'static str {
        match self {
            Self::Sage => "#c9ddd0",
            Self::Blue => "#c8d9e6",
            Self::Rose => "#ecd0d4",
            Self::Sand => "#ead6bf",
        }
    }

    /// The nearest marker to a colour, by its hue in degrees.
    pub fn nearest(hue: f32) -> Self {
        match hue {
            20.0..70.0 => Self::Sand,
            70.0..165.0 => Self::Sage,
            165.0..265.0 => Self::Blue,
            _ => Self::Rose,
        }
    }

    /// The start tag for HTML, also inside Markdown.
    pub fn tag(self) -> String {
        format!("<mark data-color=\"{}\" style=\"background-color: {}\">", self.number(), self.color())
    }
}

/// What one layer of formatting says: a style, an element, a run of text.
/// `None` leaves things as the layer below has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub code: Option<bool>,
    pub script: Option<Script>,
    /// `Some(None)` clears it.
    pub highlight: Option<Option<Marker>>,
}

impl Look {
    pub fn cover(&mut self, upper: &Self) {
        self.bold = upper.bold.or(self.bold);
        self.italic = upper.italic.or(self.italic);
        self.underline = upper.underline.or(self.underline);
        self.strike = upper.strike.or(self.strike);
        self.code = upper.code.or(self.code);
        self.script = upper.script.or(self.script);
        self.highlight = upper.highlight.or(self.highlight);
    }
}

/// The marks of the text an importer is reading.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub script: Option<Script>,
    pub highlight: Option<Marker>,
    pub link: Option<String>,
    /// Attributes of the comment.
    pub comment: Option<Value>,
    pub ruby: Option<String>,
}

impl Marks {
    fn to_json(&self) -> Vec<Value> {
        let flags = [
            ("bold", self.bold),
            ("italic", self.italic),
            ("underline", self.underline),
            ("strike", self.strike),
            ("code", self.code),
            ("subscript", self.script == Some(Script::Sub)),
            ("superscript", self.script == Some(Script::Super)),
        ];
        let mut out: Vec<Value> = flags.iter().filter(|(_, on)| *on).map(|(name, _)| json!({ "type": name })).collect();
        if let Some(marker) = self.highlight {
            out.push(json!({ "type": "highlight", "attrs": { "color": marker.number() } }));
        }
        if let Some(href) = &self.link {
            out.push(json!({ "type": "link", "attrs": { "href": href } }));
        }
        if let Some(comment) = &self.comment {
            out.push(json!({ "type": "comment", "attrs": comment }));
        }
        if let Some(rt) = &self.ruby {
            out.push(json!({ "type": "ruby", "attrs": { "rt": rt } }));
        }
        out
    }
}

/// Inline content being put together. Text joins the text before it when their
/// marks are equal, so words that a file holds in pieces come out whole.
#[derive(Default)]
pub(crate) struct Line {
    nodes: Vec<Value>,
    last: Option<Marks>,
}

/// Characters that nobody sees and that get in the way of searching: soft
/// hyphens, zero-width spaces, byte order marks and control characters.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}' | '\u{feff}') || c.is_control() && c != '\t'
}

fn is_combining(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

impl Line {
    pub fn text(&mut self, text: &str, marks: &Marks) {
        if text.contains(is_invisible) {
            return self.text(&text.replace(is_invisible, ""), marks);
        }
        // Some Vietnamese keyboards write a letter and its accents apart. Joined
        // they look the same, and searching finds them.
        if text.contains(is_combining) && !unicode_normalization::is_nfc(text) {
            return self.text(&text.nfc().collect::<String>(), marks);
        }
        if text.is_empty() {
            return;
        }
        if self.last.as_ref() == Some(marks)
            && let Some(Value::String(before)) = self.nodes.last_mut().and_then(|n| n.get_mut("text"))
        {
            before.push_str(text);
            return;
        }
        let mut node = json!({ "type": "text", "text": text });
        let json = marks.to_json();
        if !json.is_empty() {
            node["marks"] = json.into();
        }
        self.nodes.push(node);
        self.last = Some(marks.clone());
    }

    pub fn hard_break(&mut self) {
        self.push(json!({ "type": "hardBreak" }));
    }

    pub fn footnote(&mut self, text: &str) {
        self.push(json!({ "type": "footnote", "attrs": { "text": text } }));
    }

    fn push(&mut self, node: Value) {
        self.nodes.push(node);
        self.last = None;
    }

    /// Puts a comment on the last piece of text. False if there is none, or it
    /// has a comment already.
    pub fn comment(&mut self, comment: Value) -> bool {
        let Some(text) = self.nodes.iter_mut().rfind(|node| kind(node) == "text") else {
            return false;
        };
        if marks(text).iter().any(|mark| kind(mark) == "comment") {
            return false;
        }
        let comment = json!({ "type": "comment", "attrs": comment });
        text["marks"] = marks(text).iter().cloned().chain([comment]).collect();
        self.last = None;
        true
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The content as it is, for code.
    pub fn take_raw(&mut self) -> Vec<Value> {
        self.last = None;
        std::mem::take(&mut self.nodes)
    }

    /// The finished content, without the indent some writers type and without
    /// white space or line breaks at the end.
    pub fn take(&mut self) -> Vec<Value> {
        let mut nodes = self.take_raw();
        while let Some(last) = nodes.last_mut() {
            if !shorten(last, |text| text.trim_end()) {
                break;
            }
            nodes.pop();
        }
        while let Some(first) = nodes.first_mut() {
            if !shorten(first, |text| &text[indent(text)..]) {
                break;
            }
            nodes.remove(0);
        }
        nodes
    }
}

/// Cuts white space off a text node. True when nothing is left of the node, or
/// when it is a line break.
fn shorten(node: &mut Value, cut: impl Fn(&str) -> &str) -> bool {
    match node.get_mut("text") {
        Some(Value::String(text)) => {
            let kept = cut(text);
            if kept.len() < text.len() {
                *text = kept.to_owned();
            }
            text.is_empty()
        }
        _ => kind(node) == "hardBreak",
    }
}

/// Bytes of typed indent. One ideographic space is part of a Japanese text:
/// it marks narration. Two or more are the usual indent of a Chinese one.
fn indent(text: &str) -> usize {
    let wide = text.chars().take_while(|&c| c == '\u{3000}').count();
    if wide == 1 {
        return 0;
    }
    text.len() - text.trim_start().len()
}

/// Inline content as a tree, so that a mark which neighbours share opens once.
pub(crate) enum Span<'a> {
    Node(&'a Value),
    Mark(&'a Value, Vec<Span<'a>>),
}

/// Marks that exporters write, the outermost first where two cover the same
/// text. Private comments are not among them.
const EXPORTED: [&str; 10] =
    ["link", "highlight", "bold", "italic", "underline", "strike", "superscript", "subscript", "ruby", "code"];

pub(crate) fn spans(nodes: &[Value]) -> Vec<Span<'_>> {
    nest(nodes, &mut Vec::new())
}

pub(crate) fn marks(node: &Value) -> &[Value] {
    node.get("marks").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// A footnote is written as a link, which cannot be inside another one.
fn written(node: &Value) -> impl Iterator<Item = &Value> {
    let is_note = kind(node) == "footnote";
    marks(node).iter().filter(move |mark| !is_note || kind(mark) != "link")
}

fn nest<'a>(nodes: &'a [Value], open: &mut Vec<&'a Value>) -> Vec<Span<'a>> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(node) = nodes.get(at) {
        // The mark that reaches furthest goes outside.
        let outer = written(node)
            .filter(|mark| !open.contains(mark))
            .filter_map(|mark| Some((mark, EXPORTED.iter().position(|&name| name == kind(mark))?)))
            .map(|(mark, rank)| {
                let reach = nodes[at..].iter().take_while(|n| written(n).any(|own| own == mark)).count();
                (mark, rank, reach)
            })
            .max_by_key(|&(_, rank, reach)| (reach, std::cmp::Reverse(rank)));
        match outer {
            Some((mark, _, reach)) => {
                open.push(mark);
                out.push(Span::Mark(mark, nest(&nodes[at..at + reach], open)));
                open.pop();
                at += reach;
            }
            None => {
                out.push(Span::Node(node));
                at += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_pieces_and_trims() {
        let (plain, italic) = (Marks::default(), Marks { italic: true, ..Marks::default() });
        let mut line = Line::default();
        for (text, marks) in [("\t ", &plain), (" Mor", &plain), ("ning ", &plain), ("li", &italic), ("ght ", &italic)]
        {
            line.text(text, marks);
        }
        line.hard_break();
        let want = json!([
            {"type":"text","text":"Morning "},
            {"type":"text","text":"light","marks":[{"type":"italic"}]}]);
        assert_eq!(Value::Array(line.take()), want);

        for (text, kept) in [("\u{3000}\u{3000}夜深了", "夜深了"), ("\u{3000}夜が", "\u{3000}夜が")] {
            line.text(text, &plain);
            assert_eq!(line.take()[0]["text"], kept);
        }
    }

    #[test]
    fn nests_marks_by_reach() {
        let mark = |name: &str| json!({ "type": name });
        let nodes = [
            json!({"type":"text","text":"a","marks":[mark("bold"), mark("comment"), mark("italic")]}),
            json!({"type":"text","text":"b","marks":[mark("italic"), mark("bold")]}),
            json!({"type":"text","text":"c","marks":[mark("bold")]}),
        ];
        fn show(spans: &[Span]) -> String {
            spans
                .iter()
                .map(|span| match span {
                    Span::Node(node) => node["text"].as_str().unwrap_or("").to_owned(),
                    Span::Mark(mark, inner) => format!("{}({})", kind(mark), show(inner)),
                })
                .collect()
        }
        assert_eq!(show(&spans(&nodes)), "bold(italic(ab)c)");
    }

    #[test]
    fn tokens_round_trip() {
        let block = json!({"type":"paragraph","content":[
            {"type":"text","text":"She said, "},
            {"type":"text","text":"no more","marks":[{"type":"italic"}]},
            {"type":"hardBreak"},
            {"type":"text","text":"再见。"}]});
        assert_eq!(Value::Array(untokenize(&tokens(&block))), block["content"]);
        assert_eq!(split("She said, 再见"), ["She", " ", "said", ",", " ", "再", "见"]);
    }
}
