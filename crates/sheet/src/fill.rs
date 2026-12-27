//! Continues a row or column of cells: 1, 2, 3; Mon, Tue; Chapter 1, Chapter 2.

use std::rc::Rc;

use unicode_normalization::UnicodeNormalization;

use crate::address::Axis;
use crate::content::Cell;
use crate::dates::{add_months, from_serial, like, parse as parse_date, same_case};
use crate::format::{decimals_of, grouped};
use crate::lexer::is_formula;
use crate::numbers::{self, fixed, precise, scale, short, trim};
use crate::references::shifted;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Repeats a single number and continues everything else.
    Auto,
    /// The opposite of that.
    Flip,
    Copy,
    Series,
}

type List = &'static [&'static str];

const LISTS: [List; 11] = [
    &["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    &["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    &["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    &[
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    &["Thứ Hai", "Thứ Ba", "Thứ Tư", "Thứ Năm", "Thứ Sáu", "Thứ Bảy", "Chủ Nhật"],
    &["T2", "T3", "T4", "T5", "T6", "T7", "CN"],
    &[
        "Tháng 1",
        "Tháng 2",
        "Tháng 3",
        "Tháng 4",
        "Tháng 5",
        "Tháng 6",
        "Tháng 7",
        "Tháng 8",
        "Tháng 9",
        "Tháng 10",
        "Tháng 11",
        "Tháng 12",
    ],
    &["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    &["星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日"],
    &["周一", "周二", "周三", "周四", "周五", "周六", "周日"],
    &["一月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "十一月", "十二月"],
];

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Number,
    Date,
    /// “May” is in two lists. Its neighbours tell which one is meant.
    List(Vec<List>),
    Count {
        before: String,
        digits: String,
        after: String,
    },
    Other,
}

struct Reading {
    kind: Kind,
    text: String,
    /// The number, the day or the place in a list. “May” has the same place in both.
    n: f64,
}

/// Cells next to each other that belong to one series.
struct Series {
    start: usize,
    cells: Vec<Reading>,
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{2fd5}' | '々' | '〇' | '〡'..='〩' | '〸'..='〻' | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{fad9}' | '\u{20000}'..='\u{3ffff}')
}

/// “Scene 7”, and 第7章 with its counting word behind the number.
fn read_count(text: &str) -> Option<Reading> {
    let number = text.trim_end_matches(is_han);
    let after = &text[number.len()..];
    let digits = number.bytes().rev().take(9).take_while(u8::is_ascii_digit).count();
    if digits == 0 || after.chars().count() > 2 {
        return None;
    }
    let (before, digits) = number.split_at(number.len() - digits);
    let n = digits.parse().ok()?;
    let kind = Kind::Count { before: before.into(), digits: digits.into(), after: after.into() };
    Some(Reading { kind, text: text.into(), n })
}

fn read(cell: Option<&Cell>) -> Reading {
    let text = cell.map_or("", Cell::text);
    let t = trim(text);
    let reading = |kind, text: &str, n| Reading { kind, text: text.into(), n };
    if t.is_empty() || is_formula(text) {
        return reading(Kind::Other, text, 0.0);
    }
    if !cell.is_some_and(Cell::is_text) {
        if let Some(n) = numbers::parse(t) {
            return reading(Kind::Number, t, n);
        }
        if let Some(day) = parse_date(t) {
            return reading(Kind::Date, t, day as f64);
        }
    }
    let word = t.nfc().collect::<String>().to_lowercase();
    let place = |list: &List| list.iter().position(|entry| entry.to_lowercase() == word);
    let lists: Vec<List> = LISTS.into_iter().filter(|list| place(list).is_some()).collect();
    if let Some(at) = lists.first().and_then(place) {
        return reading(Kind::List(lists), t, at as f64);
    }
    read_count(text).unwrap_or_else(|| reading(Kind::Other, text, 0.0))
}

fn series(cells: impl Iterator<Item = Reading>) -> Vec<Series> {
    let mut out: Vec<Series> = Vec::new();
    for (start, mut cell) in cells.enumerate() {
        if let Some(run) = out.last_mut()
            && let Some(last) = run.cells.last()
        {
            let joins = match (&last.kind, &mut cell.kind) {
                (Kind::Number, Kind::Number) | (Kind::Date, Kind::Date) => true,
                (Kind::Count { before, after, .. }, Kind::Count { before: own_before, after: own_after, .. }) => {
                    before == own_before && after == own_after
                }
                (Kind::List(lists), Kind::List(own)) => {
                    let both: Vec<List> = lists.iter().copied().filter(|list| own.contains(list)).collect();
                    let joins = !both.is_empty();
                    if joins {
                        *own = both;
                    }
                    joins
                }
                _ => false,
            };
            if joins {
                run.cells.push(cell);
                continue;
            }
        }
        out.push(Series { start, cells: vec![cell] });
    }
    out
}

/// The step from each number to the next, if it is always the same one.
fn even_step(numbers: &[f64]) -> Option<f64> {
    // Rounding takes away what 0.3 - 0.2 lacks to 0.1.
    let step = scale(numbers::round(scale(numbers[1] - numbers[0], 10)), -10);
    numbers.windows(2).all(|pair| (pair[1] - pair[0] - step).abs() < 1e-9).then_some(step)
}

/// The straight line through uneven numbers, which is how Excel continues them.
fn trend(numbers: &[f64], place: f64) -> f64 {
    let middle = (numbers.len() as f64 - 1.0) / 2.0;
    let mean = numbers.iter().sum::<f64>() / numbers.len() as f64;
    let (mut up, mut across) = (0.0, 0.0);
    for (i, n) in numbers.iter().enumerate() {
        let away = i as f64 - middle;
        up += away * (n - mean);
        across += away * away;
    }
    precise(mean + (up / across) * (place - middle), 12)
}

fn number_like(samples: &[Reading], n: f64) -> String {
    let percent = samples.iter().all(|sample| sample.text.ends_with('%'));
    let value = if percent { scale(n, 2) } else { n };
    let decimals = samples.iter().map(|sample| decimals_of(&sample.text)).max().unwrap_or(0);
    let mut text = short(value);
    if decimals > decimals_of(&text) {
        text = fixed(value, decimals);
    }
    if samples.iter().any(|sample| sample.text.contains(',')) {
        text = grouped(&text);
    }
    if percent { text + "%" } else { text }
}

fn continue_dates(serials: &[i64], place: i64) -> i64 {
    let (first, count) = (serials[0], serials.len());
    if count == 1 {
        return first + place;
    }
    let days: Vec<_> = serials.iter().map(|serial| from_serial(*serial)).collect();
    let months: Vec<f64> = days.iter().map(|day| (day.year * 12 + day.month) as f64).collect();
    if let Some(months) = even_step(&months).map(|step| step as i64).filter(|step| *step != 0) {
        // 31 January, 28 February and 31 March count as the same day of the month.
        let longest = (0..count).fold(0, |best, i| if days[i].day > days[best].day { i } else { best });
        let at = |i: i64| add_months(serials[longest], months * (i - longest as i64));
        if (0..).zip(serials).all(|(i, serial)| at(i) == *serial) {
            return at(place);
        }
    }
    let numbers: Vec<f64> = serials.iter().map(|serial| *serial as f64).collect();
    let average = || numbers::round((numbers[count - 1] - numbers[0]) / (count as f64 - 1.0));
    first + even_step(&numbers).unwrap_or_else(average) as i64 * place
}

impl Series {
    /// What stands at a place of a series that goes on in both directions. Place 0 is its first cell.
    fn at(&self, place: i64, repeat: bool) -> String {
        let count = self.cells.len();
        let own = &self.cells[place.rem_euclid(count as i64) as usize].text;
        let numbers: Vec<f64> = self.cells.iter().map(|cell| cell.n).collect();
        let step = if count == 1 { Some(1.0) } else { even_step(&numbers) };
        let (first, last) = (&self.cells[0], &self.cells[count - 1]);
        match (&first.kind, step) {
            _ if repeat => own.clone(),
            (Kind::Number, None) => number_like(&self.cells, trend(&numbers, place as f64)),
            (Kind::Number, Some(step)) => number_like(&self.cells, precise(first.n + step * place as f64, 15)),
            (Kind::Date, _) => {
                let serials: Vec<i64> = numbers.iter().map(|n| *n as i64).collect();
                like(&first.text, continue_dates(&serials, place))
            }
            (Kind::Count { before, digits, after }, Some(step)) => {
                let n = (first.n + step * place as f64).max(0.0) as i64;
                let width = if digits.starts_with('0') { digits.len() } else { 0 };
                format!("{before}{n:0width$}{after}")
            }
            // The last cell knows the lists that all of them are in.
            (Kind::List(_), _) if let Kind::List(lists) = &last.kind => {
                let list = lists[0];
                let wrap = |n: f64| n.rem_euclid(list.len() as f64);
                let stride = if count == 1 { 1.0 } else { wrap(numbers[1] - numbers[0]) };
                if numbers.windows(2).all(|pair| wrap(pair[1] - pair[0]) == stride) {
                    same_case(&first.text, list[wrap(first.n + stride * place as f64) as usize])
                } else {
                    own.clone()
                }
            }
            _ => own.clone(),
        }
    }
}

/// A line of cells that can be continued.
pub struct Line {
    cells: Vec<Option<Rc<Cell>>>,
    series: Vec<Series>,
    axis: Axis,
    repeat: bool,
}

impl Line {
    pub fn new(cells: Vec<Option<Rc<Cell>>>, axis: Axis, mode: Mode) -> Self {
        let series = series(cells.iter().map(|cell| read(cell.as_deref())));
        let single = cells.len() == 1 && series[0].cells[0].kind == Kind::Number;
        let repeat = match mode {
            Mode::Copy => true,
            Mode::Series => false,
            Mode::Auto => single,
            Mode::Flip => !single,
        };
        Self { cells, series, axis, repeat }
    }

    /// The cell at any place counted from the start of the line, also before it.
    pub fn at(&self, place: i32) -> Option<Rc<Cell>> {
        let count = self.cells.len() as i32;
        let (rounds, own) = (place.div_euclid(count), place.rem_euclid(count));
        let cell = self.cells[own as usize].as_ref()?;
        if cell.text().is_empty() {
            return Some(cell.clone());
        }
        let text = if is_formula(cell.text()) && !cell.is_text() {
            let away = place - own;
            match self.axis {
                Axis::Row => shifted(cell.text(), away, 0),
                Axis::Col => shifted(cell.text(), 0, away),
            }
        } else {
            let run = self.series.iter().rfind(|run| run.start <= own as usize)?;
            let place = i64::from(rounds) * run.cells.len() as i64 + i64::from(own) - run.start as i64;
            run.at(place, self.repeat)
        };
        Some(Rc::new(Cell { typed: Some(text.into()), ..(**cell).clone() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cells before a line if `count` is negative.
    fn fill(texts: &[&str], count: i32, mode: Mode) -> Vec<String> {
        let cells = texts.iter().map(|text| Some(Rc::new(Cell::with_text(text)))).collect();
        let line = Line::new(cells, Axis::Row, mode);
        let place = |i| if count > 0 { texts.len() as i32 + i } else { -1 - i };
        (0..count.abs()).map(|i| line.at(place(i)).unwrap().text().to_owned()).collect()
    }

    #[test]
    fn cells_are_continued() {
        let cases: [(&[&str], &[&str]); 32] = [
            (&["5"], &["5", "5"]),
            (&["1", "2"], &["3", "4"]),
            (&["1", "3"], &["5", "7"]),
            (&["0.1", "0.2"], &["0.3", "0.4"]),
            (&["1.50", "1.75"], &["2.00", "2.25"]),
            (&["1,000", "2,000"], &["3,000", "4,000"]),
            (&["10%", "20%"], &["30%", "40%"]),
            (&["10", "8"], &["6", "4"]),
            // Uneven numbers go on along the line through them.
            (&["1", "2", "4"], &["5.33333333333", "6.83333333333"]),
            (&["2026-12-30"], &["2026-12-31", "2027-01-01"]),
            (&["2026-01-01", "2026-01-08"], &["2026-01-15", "2026-01-22"]),
            (&["2026-01-31", "2026-02-28"], &["2026-03-31", "2026-04-30"]),
            (&["2026-9-9"], &["2026-9-10", "2026-9-11"]),
            (&["30 Dec 1923"], &["31 Dec 1923", "1 Jan 1924"]),
            (&["December 31, 1923"], &["January 1, 1924", "January 2, 1924"]),
            (&["Fri"], &["Sat", "Sun", "Mon"]),
            (&["monday"], &["tuesday", "wednesday"]),
            (&["MON", "WED"], &["FRI", "SUN", "TUE"]),
            (&["April", "May"], &["June", "July"]),
            (&["May"], &["Jun", "Jul"]),
            (&["Nov"], &["Dec", "Jan"]),
            (&["Thứ Bảy"], &["Chủ Nhật", "Thứ Hai"]),
            (&["星期六"], &["星期日", "星期一"]),
            (&["Tháng 12"], &["Tháng 1", "Tháng 2"]),
            (&["Chapter 1"], &["Chapter 2", "Chapter 3"]),
            (&["Scene 09"], &["Scene 10", "Scene 11"]),
            (&["第9章"], &["第10章", "第11章"]),
            (&["Chapter 1", "Chapter 3"], &["Chapter 5", "Chapter 7"]),
            (&["Mai", "Lan"], &["Mai", "Lan", "Mai"]),
            (&["1", "x"], &["2", "x", "3", "x"]),
            (&["Mon", "1", "2"], &["Tue", "3", "4", "Wed", "5"]),
            (&["=A1*2", "=B$1"], &["=A3*2", "=B$1"]),
        ];
        for (texts, expected) in cases {
            assert_eq!(fill(texts, expected.len() as i32, Mode::Auto), expected, "{texts:?}");
        }
        assert_eq!(fill(&["TRUE"], 1, Mode::Auto), ["TRUE"]);
    }

    #[test]
    fn it_goes_backwards_as_well() {
        assert_eq!(fill(&["5", "6"], -3, Mode::Auto), ["4", "3", "2"]);
        assert_eq!(fill(&["Chapter 2"], -3, Mode::Auto), ["Chapter 1", "Chapter 0", "Chapter 0"]);
        assert_eq!(fill(&["=A5"], -1, Mode::Auto), ["=A4"]);
    }

    #[test]
    fn it_copies_or_counts_when_asked_to() {
        assert_eq!(fill(&["1"], 2, Mode::Flip), ["2", "3"]);
        assert_eq!(fill(&["Mon"], 2, Mode::Flip), ["Mon", "Mon"]);
        assert_eq!(fill(&["1", "2"], 3, Mode::Copy), ["1", "2", "1"]);
    }

    #[test]
    fn looks_are_kept_and_formulas_shift_sideways() {
        let bold = |text| Rc::new(Cell { bold: true, ..Cell::with_text(text) });
        let line = Line::new(vec![Some(bold("=A1"))], Axis::Col, Mode::Auto);
        assert_eq!(line.at(2), Some(bold("=C1")));
    }
}
