//! Numbers that are pasted from a table become a chart, as `charts.ts` of Excalidraw 0.18
//! (MIT) draws it.

use crate::element::{Element, FillStyle, Font, Kind, Linear, Name, StrokeStyle, Text, TextAlign, VerticalAlign};
use crate::math::{Point, pt};
use crate::palette::SHADES;
use crate::{fonts, text};

const BAR: f64 = 32.0;
const GAP: f64 = 12.0;
const HEIGHT: f64 = 256.0;
const SIZE: f64 = 20.0;

/// One row of numbers, with what they are for.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub title: Option<String>,
    pub labels: Vec<String>,
    pub values: Vec<f64>,
    /// As it was pasted.
    pub words: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chart {
    Bars,
    Line,
}

/// A number with a sign, a currency or a percent sign.
fn number(cell: &str) -> Option<f64> {
    let sign = |text: &str| -> (f64, usize) {
        match text.chars().next() {
            Some('-') => (-1.0, 1),
            Some('+') => (1.0, 1),
            _ => (1.0, 0),
        }
    };
    let (first, taken) = sign(cell);
    let rest = &cell[taken..];
    let rest = rest.strip_prefix(['$', '€', '£', '¥', '₩']).unwrap_or(rest);
    let (second, more) = if taken == 0 { sign(rest) } else { (1.0, 0) };
    let digits = rest[more..].strip_suffix('%').unwrap_or(&rest[more..]);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let digits = digits.replace(',', "");
    // What comes after a second dot doesn't count.
    let end = digits.match_indices('.').nth(1).map_or(digits.len(), |(at, _)| at);
    digits[..end].parse::<f64>().ok().map(|n| n * first * second)
}

fn all_numbers(rows: &[Vec<String>], column: usize) -> bool {
    rows.iter().skip(1).all(|row| number(&row[column]).is_some())
}

fn from_cells(rows: &[Vec<String>]) -> Option<Table> {
    let columns = rows.first()?.len();
    let (label, value) = match columns {
        1 if all_numbers(rows, 0) => (None, 0),
        2 if all_numbers(rows, 1) => (Some(0), 1),
        2 if all_numbers(rows, 0) => (Some(1), 0),
        _ => return None,
    };
    let header = number(&rows[0][value]).is_none();
    let body = &rows[usize::from(header)..];
    let values: Vec<f64> = body.iter().filter_map(|row| number(&row[value])).collect();
    (values.len() >= 2 && values.len() == body.len()).then(|| Table {
        title: header.then(|| rows[0][value].clone()),
        labels: label.map(|label| body.iter().map(|row| row[label].clone()).collect()).unwrap_or_default(),
        values,
        words: String::new(),
    })
}

/// Two columns or rows at most, one of them with numbers.
pub fn read(text: &str) -> Option<Table> {
    let cells = |by: char| -> Vec<Vec<String>> {
        text.trim().split('\n').map(|line| line.trim().split(by).map(str::to_owned).collect()).collect()
    };
    let mut rows = cells('\t');
    if rows.first().is_some_and(|row| row.len() != 2) {
        rows = cells(',');
    }
    let columns = rows.first()?.len();
    if rows.iter().any(|row| row.len() != columns) {
        return None;
    }
    let table = from_cells(&rows).or_else(|| {
        let turned: Vec<Vec<String>> =
            (0..columns).map(|at| rows.iter().map(|row| row[at].clone()).collect()).collect();
        from_cells(&turned)
    })?;
    Some(Table { words: text.into(), ..table })
}

struct Drawing {
    group: Name,
    background: &'static str,
    start: Point,
    out: Vec<Element>,
}

impl Drawing {
    fn add(&mut self, kind: Kind, x: f64, y: f64, more: impl FnOnce(&mut Element)) {
        let mut one = Element::new(kind, self.start + pt(x, y));
        one.groups = vec![self.group.clone()];
        (one.background, one.fill, one.stroke_width) = (self.background.into(), FillStyle::Hachure, 1.0);
        more(&mut one);
        self.out.push(one);
    }

    fn line(&mut self, x: f64, y: f64, to: Point, faint: bool) {
        let linear = Linear { points: vec![pt(0.0, 0.0), to].into(), ..Linear::default() };
        self.add(Kind::Line(linear), x, y, |one| {
            (one.width, one.height) = (to.x.abs(), to.y.abs());
            if faint {
                (one.stroke_style, one.opacity) = (StrokeStyle::Dotted, 50.0);
            }
        });
    }

    fn words(&mut self, words: &str, x: f64, y: f64, size: f64, align: TextAlign, angle: f64) {
        let font = Font::EXCALIFONT;
        let line_height = fonts::metrics_of(&font).line_height;
        let (width, height) = text::size(words, &font, size, line_height);
        let left = match align {
            TextAlign::Center => width / 2.0,
            TextAlign::Right => width,
            _ => 0.0,
        };
        // Only the slanted names below the chart hang from their upper edge.
        let slanted = angle != 0.0;
        let (vertical, up) = if slanted { (VerticalAlign::Top, 0.0) } else { (VerticalAlign::Middle, height / 2.0) };
        let own = Text {
            text: words.into(),
            original: words.into(),
            size,
            font,
            align,
            vertical,
            container: None,
            auto_resize: true,
            line_height,
        };
        self.add(Kind::Text(own), x - left, y - up, |one| (one.width, one.height, one.angle) = (width, height, angle));
    }
}

/// With thousands apart.
fn written(n: f64) -> String {
    let whole = format!("{:.3}", n.abs());
    let (whole, part) = whole.split_once('.').unwrap_or((&whole, ""));
    let mut out = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    let part = part.trim_end_matches('0');
    let sign = if n < 0.0 { "-" } else { "" };
    if part.is_empty() { format!("{sign}{out}") } else { format!("{sign}{out}.{part}") }
}

/// The elements of a chart, from its lower left corner, in one of the colours but grey.
pub fn draw(table: &Table, chart: Chart, start: Point, colour: usize) -> Vec<Element> {
    let colours = &SHADES[2..];
    let background = colours[colour % colours.len()].all[4];
    let mut d = Drawing { group: crate::chance::id(), background, start, out: Vec::new() };
    let most = table.values.iter().copied().fold(f64::MIN, f64::max);
    let step = BAR + GAP;
    let height = |value: f64| if most == 0.0 { 0.0 } else { value / most * HEIGHT };
    if chart == Chart::Bars {
        for (at, value) in table.values.iter().enumerate() {
            let bar = height(*value);
            d.add(Kind::Rectangle, at as f64 * step + GAP, -bar - GAP, |one| (one.width, one.height) = (BAR, bar));
        }
    }
    let width = step * table.values.len() as f64 + GAP;
    if let Some(title) = table.title.as_deref().filter(|title| !title.is_empty()) {
        d.words(title, width / 2.0, -HEIGHT - GAP * 2.0 - SIZE, SIZE, TextAlign::Center, 0.0);
    }
    for (at, label) in table.labels.iter().enumerate() {
        let short: String = if label.chars().count() > 8 {
            label.chars().take(5).chain("...".chars()).collect()
        } else {
            label.clone()
        };
        d.words(&short, at as f64 * step + GAP * 2.0, GAP / 2.0, 16.0, TextAlign::Center, 5.87);
    }
    d.words("0", -GAP, -GAP, SIZE, TextAlign::Right, 0.0);
    let line = SIZE * 1.25;
    d.words(&written(most), -GAP, -HEIGHT - line / 2.0, SIZE, TextAlign::Right, 0.0);
    d.line(0.0, 0.0, pt(width, 0.0), false);
    d.line(0.0, 0.0, pt(0.0, -HEIGHT - GAP * 2.0), false);
    d.line(0.0, -HEIGHT - GAP, pt(width, 0.0), true);
    if chart == Chart::Line {
        let points: Vec<Point> =
            table.values.iter().enumerate().map(|(at, value)| pt(at as f64 * step, -height(*value))).collect();
        d.add(Kind::Line(Linear::default()), GAP + BAR / 2.0, -GAP, |one| {
            one.stroke_width = 2.0;
            one.set_points(points.into());
        });
        for (at, value) in table.values.iter().enumerate() {
            let down = height(*value) + GAP / 2.0 + GAP;
            d.line(at as f64 * step + GAP + BAR / 2.0, -down, pt(0.0, down), true);
        }
        for (at, value) in table.values.iter().enumerate() {
            let (x, y) = (at as f64 * step + GAP / 2.0 + BAR / 2.0, -height(*value) + GAP / 2.0 - GAP * 2.0);
            d.add(Kind::Ellipse, x, y, |one| {
                (one.width, one.height, one.fill, one.stroke_width) = (GAP, GAP, FillStyle::Solid, 2.0);
            });
        }
    }
    d.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_told_from_other_texts() {
        let table = read("Month\tRain\nMay\t$1,200.5\nJune\t-30%").unwrap();
        assert_eq!((table.title.as_deref(), &table.values[..]), (Some("Rain"), &[1200.5, -30.0][..]));
        assert_eq!(table.labels, ["May", "June"]);
        assert_eq!(read("1\n2\n3").unwrap().values, [1.0, 2.0, 3.0]);
        assert_eq!(read("a,b,c\n1,2,3").unwrap().labels, ["a", "b", "c"]);
        for text in ["Two words", "The quay\nat night", "1", "a\tb\nc\td", "1\t2\t3\n4\t5\t6\n7\t8\t9"] {
            assert_eq!(read(text), None, "{text}");
        }
        assert_eq!((written(1_234_567.5), written(-12.0)), ("1,234,567.5".into(), "-12".into()));
    }

    #[test]
    fn a_chart_is_one_group() {
        let table = read("May\t4\nJune\t8").unwrap();
        for (chart, count) in [(Chart::Bars, 2 + 2 + 2 + 3), (Chart::Line, 2 + 2 + 3 + 1 + 2 + 2)] {
            let all = draw(&table, chart, pt(100.0, 200.0), 1);
            assert_eq!(all.len(), count);
            assert!(all.iter().all(|one| one.groups == all[0].groups));
        }
        let bars = draw(&table, Chart::Bars, pt(100.0, 200.0), 1);
        assert_eq!((bars[1].x, bars[1].y, bars[1].width, bars[1].height), (156.0, -68.0, 32.0, 256.0));
    }
}
