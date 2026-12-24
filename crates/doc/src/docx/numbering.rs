//! The numbers Word shows before headings and list entries. They are not in
//! the text, so they have to be counted again.

use std::collections::HashMap;

use super::xml::Element;
use crate::outline::to_roman;

const LEVELS: usize = 9;

#[derive(Default)]
pub(super) struct Numbering {
    lists: HashMap<String, List>,
    /// The number that each level of a definition reached.
    reached: HashMap<String, [Option<i64>; LEVELS]>,
}

struct List {
    definition: String,
    levels: Vec<Level>,
    /// Numbers to start at when the list is first used.
    restarts: Vec<(usize, i64)>,
}

#[derive(Clone)]
struct Level {
    format: String,
    /// `Chapter %1`, where `%1` stands for the number of the first level.
    text: String,
    start: i64,
    style: Option<String>,
}

pub(super) struct Number {
    pub value: i64,
    pub label: String,
    pub is_bullet: bool,
}

impl Numbering {
    pub fn parse(root: &Element) -> Self {
        let named = |name: &'static str| root.elements().filter(move |child| child.name() == name);
        let definitions: Vec<&Element> = named("abstractNum").collect();
        let definition = |id: &str| {
            let found = definitions.iter().find(|d| d.attr("abstractNumId").as_deref() == Some(id));
            let link = found?.child("numStyleLink").and_then(|link| link.attr("val"));
            let Some(link) = link else { return found.copied() };
            definitions
                .iter()
                .copied()
                .find(|definition| definition.child("styleLink").and_then(|l| l.attr("val")).as_deref() == Some(&*link))
        };
        let mut lists = HashMap::new();
        for list in named("num") {
            let Some(id) = list.attr("numId") else { continue };
            let Some(target) = list.child("abstractNumId").and_then(|id| id.attr("val")) else { continue };
            let mut levels = vec![Level::default(); LEVELS];
            let define = |levels: &mut Vec<Level>, parent: &Element| {
                for level in parent.elements().filter(|child| child.name() == "lvl") {
                    if let Some(slot) = place(level).and_then(|at| levels.get_mut(at)) {
                        *slot = Level::parse(level);
                    }
                }
            };
            if let Some(definition) = definition(&target) {
                define(&mut levels, definition);
            }
            let mut restarts = Vec::new();
            for change in list.elements().filter(|child| child.name() == "lvlOverride") {
                define(&mut levels, change);
                let start = change.child("startOverride").and_then(|start| start.attr("val"));
                restarts.extend(place(change).zip(start.and_then(|start| start.parse().ok())));
            }
            lists.insert(id, List { definition: target, levels, restarts });
        }
        Self { lists, reached: HashMap::new() }
    }

    /// The level of a list that belongs to a style.
    pub fn level_of(&self, id: &str, style: Option<&str>) -> usize {
        let levels = self.lists.get(id).map(|list| &list.levels);
        let at = levels.and_then(|levels| {
            levels.iter().position(|level| level.style.is_some() && level.style.as_deref() == style)
        });
        at.unwrap_or(0)
    }

    /// Counts one paragraph and returns its number. `None` when it shows none.
    pub fn count(&mut self, id: &str, level: usize) -> Option<Number> {
        let list = self.lists.get_mut(id)?;
        let level = level.min(LEVELS - 1);
        let reached = self.reached.entry(list.definition.clone()).or_default();
        for (level, start) in list.restarts.drain(..) {
            if let Some(slot) = reached.get_mut(level) {
                *slot = Some(start.saturating_sub(1));
            }
        }
        let value = reached[level].map_or(list.levels[level].start, |value| value.saturating_add(1));
        reached[level] = Some(value);
        reached[level + 1..].fill(None);

        let own = &list.levels[level];
        let mut label = String::new();
        let mut chars = own.text.chars().peekable();
        while let Some(c) = chars.next() {
            let number = chars.peek().and_then(|c| c.to_digit(10)).filter(|_| c == '%');
            match number.and_then(|n| (n as usize).checked_sub(1)).filter(|&at| at < LEVELS) {
                Some(at) => {
                    chars.next();
                    let other = &list.levels[at];
                    label.push_str(&write(reached[at].unwrap_or(other.start), &other.format));
                }
                None => label.push(c),
            }
        }
        let label = label.trim().to_owned();
        // A bullet can be a picture, with no text.
        let is_bullet = own.format == "bullet";
        (is_bullet || !label.is_empty()).then_some(Number { value, label, is_bullet })
    }
}

fn place(element: &Element) -> Option<usize> {
    element.attr("ilvl")?.parse().ok()
}

impl Default for Level {
    fn default() -> Self {
        Self { format: "none".into(), text: String::new(), start: 1, style: None }
    }
}

impl Level {
    fn parse(level: &Element) -> Self {
        let value = |name: &str| level.child(name).and_then(|child| child.attr("val"));
        Self {
            format: value("numFmt").unwrap_or_else(|| "decimal".into()),
            text: value("lvlText").unwrap_or_default(),
            start: value("start").and_then(|start| start.parse().ok()).unwrap_or(1),
            style: value("pStyle"),
        }
    }
}

fn write(value: i64, format: &str) -> String {
    let Ok(number) = u32::try_from(value) else { return value.to_string() };
    match format {
        "none" => String::new(),
        "decimalZero" => format!("{number:02}"),
        "upperRoman" => to_roman(number),
        "lowerRoman" => to_roman(number).to_lowercase(),
        "upperLetter" => letters(number),
        "lowerLetter" => letters(number).to_lowercase(),
        "cardinalText" => words(number),
        "chineseCounting"
        | "chineseCountingThousand"
        | "japaneseCounting"
        | "taiwaneseCounting"
        | "taiwaneseCountingThousand" => han(number),
        _ => number.to_string(),
    }
}

/// A to Z, then AA to ZZ.
fn letters(number: u32) -> String {
    let Some(at) = number.checked_sub(1) else { return String::new() };
    let letter = char::from(b'A' + (at % 26) as u8);
    letter.to_string().repeat((at / 26 + 1).min(20) as usize)
}

fn words(number: u32) -> String {
    const SMALL: [&str; 20] = [
        "Zero",
        "One",
        "Two",
        "Three",
        "Four",
        "Five",
        "Six",
        "Seven",
        "Eight",
        "Nine",
        "Ten",
        "Eleven",
        "Twelve",
        "Thirteen",
        "Fourteen",
        "Fifteen",
        "Sixteen",
        "Seventeen",
        "Eighteen",
        "Nineteen",
    ];
    const TENS: [&str; 10] = ["", "", "Twenty", "Thirty", "Forty", "Fifty", "Sixty", "Seventy", "Eighty", "Ninety"];
    match number {
        0..20 => SMALL[number as usize].into(),
        20..100 if number.is_multiple_of(10) => TENS[(number / 10) as usize].into(),
        20..100 => format!("{}-{}", TENS[(number / 10) as usize], SMALL[(number % 10) as usize]),
        _ => number.to_string(),
    }
}

fn han(number: u32) -> String {
    const DIGITS: [&str; 10] = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    if number == 0 || number > 9999 {
        return number.to_string();
    }
    let mut out = String::new();
    let mut gap = false;
    for (worth, unit) in [(1000, "千"), (100, "百"), (10, "十"), (1, "")] {
        let digit = (number / worth % 10) as usize;
        if digit == 0 {
            gap = !out.is_empty();
            continue;
        }
        if gap {
            out.push_str(DIGITS[0]);
            gap = false;
        }
        // 十二, not 一十二.
        if !(worth == 10 && digit == 1 && out.is_empty()) {
            out.push_str(DIGITS[digit]);
        }
        out.push_str(unit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docx::xml;

    #[test]
    fn counts_like_word() {
        let text = r#"<w:numbering xmlns:w="w">
            <w:abstractNum w:abstractNumId="0">
              <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="Part %1"/></w:lvl>
              <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2"/><w:pStyle w:val="H2"/></w:lvl>
              <w:lvl w:ilvl="2"><w:numFmt w:val="bullet"/><w:lvlText w:val="·"/></w:lvl>
            </w:abstractNum>
            <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
            <w:num w:numId="2"><w:abstractNumId w:val="0"/>
              <w:lvlOverride w:ilvl="0"><w:startOverride w:val="5"/></w:lvlOverride></w:num>
          </w:numbering>"#;
        let mut numbering = Numbering::parse(&xml::parse(text, "x").unwrap());
        let mut label = |id, level| numbering.count(id, level).map(|number| number.label);
        let got: Vec<_> = [("1", 0), ("1", 1), ("1", 1), ("1", 0), ("1", 1), ("2", 0), ("2", 0), ("1", 2), ("1", 3)]
            .into_iter()
            .map(|(id, level)| label(id, level).unwrap_or_default())
            .collect();
        assert_eq!(got, ["Part I", "I.1", "I.2", "Part II", "II.1", "Part V", "Part VI", "·", ""]);
        assert_eq!(numbering.level_of("1", Some("H2")), 1);
    }

    #[test]
    fn writes_numbers() {
        assert_eq!(
            [1, 10, 12, 20, 21, 105, 110].map(han),
            ["一", "十", "十二", "二十", "二十一", "一百零五", "一百一十"]
        );
        assert_eq!([7, 20, 42, 100].map(words), ["Seven", "Twenty", "Forty-Two", "100"]);
        assert_eq!([1, 26, 27].map(letters), ["A", "Z", "AA"]);
    }
}
