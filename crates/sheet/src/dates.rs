//! Dates as day numbers. Day 0 is 30 December 1899, which gives the numbers Excel and
//! Google Sheets use from March 1900 on. Earlier days are negative, so a story can be
//! set in any century. The Gregorian calendar runs backwards through all of them.

use std::ops::{Range, RangeInclusive};
use std::time::Duration;

use huangnotes_base::time;

const UNIX_DAY: i64 = 25569;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarDay {
    pub year: i64,
    pub month: i64,
    pub day: i64,
}

/// Months and days may run over: month 14 is February of the next year.
pub fn to_serial(year: i64, month: i64, day: i64) -> i64 {
    let over = (month - 1).div_euclid(12);
    let m = month - over * 12;
    // Counting years from March puts the leap day last.
    let y = year + over - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let day_of_year = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468 + UNIX_DAY
}

pub fn from_serial(serial: i64) -> CalendarDay {
    let z = serial - UNIX_DAY + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    CalendarDay { year: year_of_era + era * 400 + i64::from(month <= 2), month, day }
}

fn days_in_month(year: i64, month: i64) -> i64 {
    to_serial(year, month + 1, 1) - to_serial(year, month, 1)
}

/// The day a number stands for, if it is one of the years 1 to 9999.
pub fn day_of(serial: f64) -> Option<i64> {
    let days = to_serial(1, 1, 1)..=to_serial(9999, 12, 31);
    let day = serial.floor();
    (day >= *days.start() as f64 && day <= *days.end() as f64).then_some(day as i64)
}

/// The same day some months on, or the last day of a month that is too short.
pub fn add_months(serial: i64, months: i64) -> i64 {
    let CalendarDay { year, month, day } = from_serial(serial);
    let first = from_serial(to_serial(year, month + months, 1));
    to_serial(first.year, first.month, day.min(days_in_month(first.year, first.month)))
}

pub fn show(serial: i64) -> String {
    let CalendarDay { year, month, day } = from_serial(serial);
    format!("{year:04}-{month:02}-{day:02}")
}

/// By the clock on the wall.
pub fn today() -> i64 {
    parse(&time::today()).unwrap_or(UNIX_DAY)
}

/// How long it is until the next day begins, and a second more.
pub fn until_tomorrow() -> Duration {
    let clock = time::clock_time(time::now());
    let (hours, minutes) = clock.split_once(':').unwrap_or_default();
    let gone = hours.parse().unwrap_or(0) * 60 + minutes.parse().unwrap_or(0);
    Duration::from_secs((24 * 60 - gone.min(24 * 60 - 1)) * 60 + 1)
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// Where the parts of a typed date stand in its text.
struct Typed {
    year: Range<usize>,
    month: Range<usize>,
    day: Range<usize>,
    /// 2026-12-31 and not 31 Dec 2026.
    numeric: bool,
}

/// Goes through a text from the left.
struct Scan<'a>(&'a str, usize);

impl Scan<'_> {
    fn run(&mut self, count: RangeInclusive<usize>, fits: fn(&u8) -> bool) -> Option<Range<usize>> {
        let length = self.0.as_bytes()[self.1..].iter().take(*count.end()).take_while(|b| fits(b)).count();
        let start = self.1;
        self.1 += length;
        count.contains(&length).then_some(start..self.1)
    }

    fn digits(&mut self, count: RangeInclusive<usize>) -> Option<Range<usize>> {
        self.run(count, u8::is_ascii_digit)
    }

    fn name(&mut self) -> Option<Range<usize>> {
        self.run(3..=9, u8::is_ascii_alphabetic)
    }

    fn one_of(&mut self, wanted: &[char]) -> Option<char> {
        let next = self.0[self.1..].chars().next().filter(|c| wanted.contains(c))?;
        self.1 += next.len_utf8();
        Some(next)
    }

    fn end(&self) -> Option<()> {
        (self.1 == self.0.len()).then_some(())
    }
}

impl Typed {
    fn read(text: &str) -> Option<Self> {
        // Most texts aren't dates, and this is asked for every cell.
        if text.len() < 8 || text.len() > 40 || !text.bytes().any(|b| b.is_ascii_digit()) {
            return None;
        }
        [Self::numeric, Self::day_first, Self::month_first, Self::chinese]
            .into_iter()
            .find_map(|form| form(&mut Scan(text, 0)))
    }

    /// 2026-12-24, 2026/12/24 and 2026.12.24
    fn numeric(scan: &mut Scan) -> Option<Self> {
        let year = scan.digits(4..=4)?;
        let sign = scan.one_of(&['-', '/', '.'])?;
        let month = scan.digits(1..=2)?;
        scan.one_of(&[sign])?;
        let day = scan.digits(1..=2)?;
        scan.end()?;
        Some(Self { year, month, day, numeric: true })
    }

    /// 24 Dec 2026 and 24-December-2026
    fn day_first(scan: &mut Scan) -> Option<Self> {
        let day = scan.digits(1..=2)?;
        scan.one_of(&[' ', '-'])?;
        let month = scan.name()?;
        let _ = (scan.one_of(&['.']), scan.one_of(&[',']));
        scan.one_of(&[' ', '-'])?;
        let year = scan.digits(4..=4)?;
        scan.end()?;
        Some(Self { year, month, day, numeric: false })
    }

    /// Dec 24, 2026
    fn month_first(scan: &mut Scan) -> Option<Self> {
        let month = scan.name()?;
        let _ = scan.one_of(&['.']);
        scan.one_of(&[' '])?;
        let day = scan.digits(1..=2)?;
        let _ = scan.one_of(&[',']);
        scan.one_of(&[' '])?;
        let year = scan.digits(4..=4)?;
        scan.end()?;
        Some(Self { year, month, day, numeric: false })
    }

    /// 2026年12月24日
    fn chinese(scan: &mut Scan) -> Option<Self> {
        let year = scan.digits(4..=4)?;
        scan.one_of(&['年'])?;
        let month = scan.digits(1..=2)?;
        scan.one_of(&['月'])?;
        let day = scan.digits(1..=2)?;
        scan.one_of(&['日'])?;
        scan.end()?;
        Some(Self { year, month, day, numeric: false })
    }
}

/// Reads a typed date. Forms like 5/6/2026 stay text: which number is the month depends
/// on the reader, and a synced sheet must not change with the device.
pub fn parse(text: &str) -> Option<i64> {
    let typed = Typed::read(text)?;
    let number = |part: &Range<usize>| text[part.clone()].parse::<i64>().ok();
    let month = number(&typed.month).or_else(|| {
        let name = text[typed.month.clone()].to_ascii_lowercase();
        MONTHS.iter().position(|month| month.starts_with(&name)).map(|at| at as i64 + 1)
    })?;
    let (year, day) = (number(&typed.year)?, number(&typed.day)?);
    let sound = year >= 1 && (1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day);
    sound.then(|| to_serial(year, month, day))
}

/// Gives a word the capitals of another: DEC for a list that began with NOV.
pub fn same_case(sample: &str, word: &str) -> String {
    if sample == sample.to_lowercase() {
        return word.to_lowercase();
    }
    if sample == sample.to_uppercase() {
        return word.to_uppercase();
    }
    let mut letters = word.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

/// Writes a date the way another one was typed.
pub fn like(typed: &str, serial: i64) -> String {
    let (Some(old), Some(_)) = (Typed::read(typed), day_of(serial as f64)) else { return show(serial) };
    let date = from_serial(serial);
    // 2026-12-31 is followed by 2027-01-01, but 31 Dec 2026 by 1 Jan 2027.
    let digits = |part: &str, n: i64| {
        let two = part.starts_with('0') || (old.numeric && part.len() == 2);
        if two { format!("{n:02}") } else { n.to_string() }
    };
    let month = &typed[old.month.clone()];
    let month = if month.starts_with(|c: char| c.is_ascii_digit()) {
        digits(month, date.month)
    } else {
        let name = MONTHS[date.month as usize - 1];
        same_case(month, if month.len() > 4 { name } else { &name[..3] })
    };
    let mut parts = [
        (old.year.clone(), format!("{:04}", date.year)),
        (old.month.clone(), month),
        (old.day.clone(), digits(&typed[old.day.clone()], date.day)),
    ];
    parts.sort_by_key(|(place, _)| std::cmp::Reverse(place.start));
    let mut out = typed.to_owned();
    for (place, part) in parts {
        out.replace_range(place, &part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_counted_as_in_excel() {
        assert_eq!((to_serial(1899, 12, 30), to_serial(1900, 3, 1), to_serial(2026, 12, 24)), (0, 61, 46380));
        assert_eq!(show(to_serial(1815, 6, 18)), "1815-06-18");
        for serial in [-693_593, -1, 0, 59, 60, 46380, 2_958_465] {
            let CalendarDay { year, month, day } = from_serial(serial);
            assert_eq!(to_serial(year, month, day), serial);
        }
        assert_eq!((day_of(-693_594.0), day_of(-693_593.0)), (None, Some(-693_593)));
        assert_eq!((day_of(2_958_465.9), day_of(2_958_466.0), day_of(f64::NAN)), (Some(2_958_465), None, None));
    }

    #[test]
    fn dates_are_read_in_the_forms_people_type() {
        let day = to_serial(2026, 12, 4);
        for typed in [
            "2026-12-04",
            "2026/12/4",
            "2026.12.4",
            "4 Dec 2026",
            "4-december-2026",
            "04 Dec., 2026",
            "Dec 4, 2026",
            "DEC. 4 2026",
            "2026年12月4日",
        ] {
            assert_eq!(parse(typed), Some(day), "{typed}");
        }
        for typed in
            ["5/6/2026", "2026-02-30", "2026-13-01", "2026-1/2", "4 Dex 2026", "0000-01-01", "2026-12-041", "Dec"]
        {
            assert_eq!(parse(typed), None, "{typed}");
        }
        assert!(today() > day - 40);
    }
}
