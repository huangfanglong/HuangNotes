//! The little CSS that decides what a text means: italics, bold, alignment.
//! Word processors and e-book tools put these into styles, not elements.

use std::collections::HashMap;

use super::dom::{Dom, Id};
use crate::inline::{Look, Marker, Script};

/// What the styles of one element say.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Declared {
    pub look: Look,
    pub align: Option<&'static str>,
    pub float: Option<&'static str>,
    /// Whether line breaks and spaces in the source count.
    pub pre: Option<bool>,
    pub hidden: bool,
}

impl Declared {
    pub fn parse(declarations: &str) -> Self {
        let mut out = Self::default();
        for (name, value) in properties(declarations) {
            out.set(&name, &value);
        }
        out
    }

    fn set(&mut self, name: &str, value: &str) {
        let has = |word: &str| value.split([' ', ',']).any(|part| part == word);
        let look = &mut self.look;
        match name {
            "font-weight" => look.bold = weight(value).or(look.bold),
            "font-style" => look.italic = slant(value).or(look.italic),
            "font" => {
                look.bold = Some(value.split(' ').any(|part| weight(part) == Some(true)));
                look.italic = Some(value.split(' ').any(|part| slant(part) == Some(true)));
            }
            "text-decoration" | "text-decoration-line" => {
                look.underline = Some(has("underline"));
                look.strike = Some(has("line-through"));
            }
            "vertical-align" => match value {
                "super" => look.script = Some(Script::Super),
                "sub" => look.script = Some(Script::Sub),
                "baseline" => look.script = Some(Script::Normal),
                _ => {}
            },
            "background" | "background-color" | "mso-highlight" => {
                if let Some(marker) = highlight(value) {
                    look.highlight = Some(Some(marker));
                }
            }
            "text-align" => self.align = align(value).or(self.align),
            "float" => {
                self.float = ["left", "right"].into_iter().find(|&side| side == value);
            }
            "white-space" => {
                self.pre = match value {
                    "pre" | "pre-wrap" | "pre-line" | "break-spaces" => Some(true),
                    "normal" | "nowrap" => Some(false),
                    _ => self.pre,
                }
            }
            "display" => self.hidden = value == "none",
            "mso-hide" => self.hidden = value == "all",
            _ => {}
        }
    }

    fn cover(&mut self, upper: &Self) {
        self.look.cover(&upper.look);
        self.align = upper.align.or(self.align);
        self.float = upper.float.or(self.float);
        self.pre = upper.pre.or(self.pre);
        self.hidden |= upper.hidden;
    }
}

fn properties(declarations: &str) -> impl Iterator<Item = (String, String)> {
    declarations.split(';').filter_map(|declaration| {
        let (name, value) = declaration.split_once(':')?;
        let value = value.trim().trim_end_matches("!important").trim_end().to_ascii_lowercase();
        Some((name.trim().to_ascii_lowercase(), value))
    })
}

/// One property of a style attribute.
pub(crate) fn property(style: &str, wanted: &str) -> Option<String> {
    properties(style).find(|(name, _)| name == wanted).map(|(_, value)| value)
}

fn weight(value: &str) -> Option<bool> {
    match value {
        "bold" | "bolder" => Some(true),
        "normal" | "lighter" => Some(false),
        _ => value.parse::<u16>().ok().filter(|w| (100..=1000).contains(w)).map(|w| w >= 600),
    }
}

fn slant(value: &str) -> Option<bool> {
    match value.split(' ').next() {
        Some("italic" | "oblique") => Some(true),
        Some("normal") => Some(false),
        _ => None,
    }
}

pub(crate) fn align(value: &str) -> Option<&'static str> {
    match value.to_ascii_lowercase().as_str() {
        "left" | "start" => Some("left"),
        "center" | "-webkit-center" | "middle" => Some("center"),
        "right" | "end" => Some("right"),
        "justify" => Some("justify"),
        _ => None,
    }
}

type Rgb = [u8; 3];

/// `rgb(255, 255, 0)`
fn color_function(value: &str) -> Option<Rgb> {
    let inner = value[value.find("rgb")?..].split_once('(')?.1.split_once(')')?.0;
    let mut parts = inner.split([',', ' ', '/']).filter(|part| !part.is_empty());
    let mut channel = || parts.next()?.parse::<f32>().ok().map(|c| c.clamp(0.0, 255.0) as u8);
    let rgb = [channel()?, channel()?, channel()?];
    let clear = parts.next().is_some_and(|alpha| alpha.trim_end_matches('%').parse() == Ok(0.0));
    (!clear).then_some(rgb)
}

/// A colour in the other forms that programs write.
fn color(value: &str) -> Option<Rgb> {
    const NAMES: &[(&str, Rgb)] = &[
        ("yellow", [255, 255, 0]),
        ("lime", [0, 255, 0]),
        ("aqua", [0, 255, 255]),
        ("cyan", [0, 255, 255]),
        ("fuchsia", [255, 0, 255]),
        ("magenta", [255, 0, 255]),
        ("blue", [0, 0, 255]),
        ("red", [255, 0, 0]),
        ("navy", [0, 0, 128]),
        ("teal", [0, 128, 128]),
        ("green", [0, 128, 0]),
        ("purple", [128, 0, 128]),
        ("maroon", [128, 0, 0]),
        ("olive", [128, 128, 0]),
        ("gray", [128, 128, 128]),
        ("silver", [192, 192, 192]),
        ("orange", [255, 165, 0]),
        ("pink", [255, 192, 203]),
        ("lightgreen", [144, 238, 144]),
        ("lightblue", [173, 216, 230]),
    ];
    if let Some(digits) = value.strip_prefix('#') {
        let nibbles: Option<Vec<u8>> = digits.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect();
        return match nibbles?[..] {
            [r, g, b] | [r, g, b, _] => Some([r * 17, g * 17, b * 17]),
            [r, s, g, h, b, c] | [r, s, g, h, b, c, _, _] => Some([r * 16 + s, g * 16 + h, b * 16 + c]),
            _ => None,
        };
    }
    NAMES.iter().find(|(name, _)| *name == value).map(|(_, rgb)| *rgb)
}

/// Whether a background looks like a marker pen. White, black and the greys of
/// dark pages come along with copied text and mean nothing.
fn is_marker(rgb: &Rgb) -> bool {
    let (max, min) = (rgb.iter().max().unwrap_or(&0), rgb.iter().min().unwrap_or(&0));
    *max >= 128 && max - min >= 16
}

/// The marker nearest to a background, if that is the colour of one.
pub(crate) fn highlight(value: &str) -> Option<Marker> {
    let rgb = color_function(value).or_else(|| value.split(' ').find_map(color));
    rgb.filter(is_marker).map(|rgb| Marker::nearest(hue(rgb)))
}

/// The hue of a colour that is not grey, in degrees.
fn hue(rgb: Rgb) -> f32 {
    let [r, g, b] = rgb.map(f32::from);
    let max = r.max(g).max(b);
    let spread = max - r.min(g).min(b);
    let sixth = match max {
        _ if max == r => (g - b) / spread,
        _ if max == g => 2.0 + (b - r) / spread,
        _ => 4.0 + (r - g) / spread,
    };
    (sixth * 60.0).rem_euclid(360.0)
}

/// The rules of style sheets, for selectors made of elements, classes and ids.
#[derive(Default)]
pub(crate) struct Sheet {
    rules: Vec<Rule>,
    /// Rules by the class, id or element that their last part names.
    index: HashMap<String, Vec<usize>>,
}

struct Rule {
    /// From the outermost element to the one the rule is about.
    path: Vec<Compound>,
    weight: usize,
    declared: Declared,
}

#[derive(Default)]
struct Compound {
    element: String,
    id: String,
    classes: Vec<String>,
}

impl Sheet {
    pub fn add(&mut self, css: &str) {
        let css = without_comments(css);
        let mut rest = css.as_str();
        while let Some(open) = rest.find(['{', ';']) {
            let selectors = rest[..open].trim();
            if rest[open..].starts_with(';') {
                rest = &rest[open + 1..];
                continue;
            }
            let end = closing_brace(&rest[open..]).map_or(rest.len(), |end| open + end);
            if !selectors.starts_with('@') {
                self.add_rules(selectors, &rest[open + 1..end]);
            }
            rest = rest.get(end + 1..).unwrap_or("");
        }
    }

    fn add_rules(&mut self, selectors: &str, declarations: &str) {
        let declared = Declared { hidden: false, ..Declared::parse(declarations) };
        if declared == Declared::default() {
            return;
        }
        for selector in selectors.split(',') {
            let parts = selector.split(|c: char| c.is_whitespace() || c == '>');
            let path: Option<Vec<Compound>> = parts.filter(|part| !part.is_empty()).map(Compound::parse).collect();
            let Some(path) = path else { continue };
            let Some(last) = path.last() else { continue };
            self.index.entry(last.key()).or_default().push(self.rules.len());
            let weight = path.iter().map(Compound::weight).sum();
            self.rules.push(Rule { path, weight, declared: declared.clone() });
        }
    }

    /// Everything the sheets and the element's own `style` say about it.
    pub fn style(&self, dom: &Dom, id: Id) -> Declared {
        let mut out = Declared::default();
        if !self.rules.is_empty() {
            let classes = dom.attr(id, "class").unwrap_or("").split_ascii_whitespace();
            let mut keys: Vec<String> = classes.map(|class| format!(".{class}")).collect();
            keys.extend(dom.attr(id, "id").map(|id| format!("#{id}")));
            keys.push(dom.name(id).to_owned());
            let mut found: Vec<usize> = keys
                .iter()
                .filter_map(|key| self.index.get(key))
                .flatten()
                .copied()
                .filter(|&rule| self.rules[rule].fits(dom, id))
                .collect();
            found.sort_unstable_by_key(|&rule| (self.rules[rule].weight, rule));
            found.dedup();
            for rule in found {
                out.cover(&self.rules[rule].declared);
            }
        }
        if let Some(style) = dom.attr(id, "style") {
            out.cover(&Declared::parse(style));
        }
        out
    }
}

impl Rule {
    fn fits(&self, dom: &Dom, id: Id) -> bool {
        let mut path = self.path.iter().rev();
        if !path.next().is_some_and(|last| last.fits(dom, id)) {
            return false;
        }
        let mut above = dom.parent(id);
        path.all(|part| {
            while let Some(at) = above {
                above = dom.parent(at);
                if part.fits(dom, at) {
                    return true;
                }
            }
            false
        })
    }
}

impl Compound {
    /// `None` for what is not understood, such as `:hover` and `[lang]`.
    fn parse(text: &str) -> Option<Self> {
        if text.contains([':', '[', '*', '+', '~', '(', '\\', '&']) {
            return None;
        }
        let mut out = Self::default();
        let mut rest = text;
        while !rest.is_empty() {
            let next = rest.char_indices().skip(1).find(|(_, c)| matches!(c, '.' | '#'));
            let (part, after) = rest.split_at(next.map_or(rest.len(), |(at, _)| at));
            match (part.strip_prefix('.'), part.strip_prefix('#')) {
                (Some(class), _) => out.classes.push(class.to_owned()),
                (_, Some(id)) => out.id = id.to_owned(),
                _ => out.element = part.to_ascii_lowercase(),
            }
            rest = after;
        }
        Some(out)
    }

    fn key(&self) -> String {
        match self.classes.first() {
            Some(class) => format!(".{class}"),
            None if !self.id.is_empty() => format!("#{}", self.id),
            None => self.element.clone(),
        }
    }

    /// Specificity: ids before classes before elements.
    fn weight(&self) -> usize {
        usize::from(!self.id.is_empty()) * 10_000 + self.classes.len() * 100 + usize::from(!self.element.is_empty())
    }

    fn fits(&self, dom: &Dom, id: Id) -> bool {
        (self.element.is_empty() || dom.name(id) == self.element)
            && (self.id.is_empty() || dom.attr(id, "id") == Some(&self.id))
            && self.classes.iter().all(|class| dom.has_class(id, |c| c == class))
    }
}

fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start..].find("*/").map_or("", |end| &rest[start + end + 2..]);
    }
    out.push_str(rest);
    out.replace("<!--", "").replace("-->", "")
}

/// Where the block that opens at the start of `text` ends.
fn closing_brace(text: &str) -> Option<usize> {
    let mut depth = 0;
    text.char_indices().find_map(|(at, c)| {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        (depth == 0).then_some(at)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_declarations() {
        let style = |text: &str| Declared::parse(text).look;
        assert_eq!(style("FONT-WEIGHT:700; font-style:italic").bold, Some(true));
        assert_eq!(style("font-weight:400").bold, Some(false));
        assert_eq!(style("font:italic bold 12pt/1.5 'Times New Roman'").italic, Some(true));
        assert_eq!(style("text-decoration:underline line-through").strike, Some(true));
        for (color, marker) in [
            ("yellow", Marker::Sand),
            ("rgb(255, 242, 204)", Marker::Sand),
            ("#00ff00", Marker::Sage),
            ("cyan", Marker::Blue),
            ("#00f", Marker::Blue),
            ("magenta", Marker::Rose),
            ("red", Marker::Rose),
            ("pink", Marker::Rose),
        ] {
            assert_eq!(style(&format!("background:{color}")).highlight, Some(Some(marker)), "{color}");
        }
        // Where one marker ends and the next begins.
        assert_eq!(
            [19.9, 20.0, 69.9, 70.0].map(Marker::nearest),
            [Marker::Rose, Marker::Sand, Marker::Sand, Marker::Sage]
        );
        assert_eq!(
            [164.9, 165.0, 264.9, 265.0].map(Marker::nearest),
            [Marker::Sage, Marker::Blue, Marker::Blue, Marker::Rose]
        );
        for refused in ["rgba(0, 0, 0, 0)", "#ffffff", "#1f2023", "#c0c0c0"] {
            assert_eq!(style(&format!("background-color:{refused}")).highlight, None, "{refused}");
        }
        assert_eq!(Declared::parse("a:b;;:;color").look, Look::default());
    }

    #[test]
    fn matches_rules_by_weight() {
        let mut sheet = Sheet::default();
        sheet.add(
            "@charset 'utf-8'; @media print { p { font-weight: bold } } /* p.a {} */
             .i { font-style: italic } p.r { font-style: normal } div .b, q { font-weight: bold }
             a:hover { font-weight: bold } p.i { } 字.é { float: left } #x { text-align: center",
        );
        let dom = Dom::parse(
            "<p class='i'>1</p><p class='i r' id=x>2</p><div><p><s class=b>3</s></p></div><s class=b>4</s>",
            false,
        );
        let mut got = Vec::new();
        for id in dom.descendants(Dom::ROOT) {
            if matches!(dom.name(id), "p" | "s") {
                let style = sheet.style(&dom, id);
                got.push((style.look.italic, style.look.bold, style.align));
            }
        }
        assert_eq!(
            got,
            [
                (Some(true), None, None),
                (Some(false), None, Some("center")),
                (None, None, None),
                (None, Some(true), None),
                (None, None, None)
            ]
        );
    }
}
