//! How many words were written on each of the last days.

use std::collections::HashMap;

use huangnotes_base::fonts::{NORMAL, T1, T3, T5, numeral, ui};
use huangnotes_base::theme::Theme;
use huangnotes_base::types::WritingDay;
use huangnotes_base::ui::{heading, quiet};
use huangnotes_base::words::{number, plural};
use rune::{El, col, el, row, text};

pub const DAYS: i64 = 30;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    pub day: Date,
    pub added: u32,
    pub removed: u32,
}

impl Bar {
    /// What the day added to the text; less than nothing counts as nothing.
    pub fn net(&self) -> u32 {
        self.added.saturating_sub(self.removed)
    }
}

/// A day of the calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    year: i64,
    month: i64,
    day: i64,
}

const MONTHS: [&str; 12] = [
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
];
const WEEKDAYS: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];

impl Date {
    /// `2026-12-24`, as the core writes it.
    pub fn read(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, '-').map(|part| part.parse().ok());
        Some(Self { year: parts.next()??, month: parts.next()??, day: parts.next()?? })
    }

    pub fn write(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Days since the beginning of 1970, by the rule that leap years follow.
    fn number(self) -> i64 {
        let year = if self.month <= 2 { self.year - 1 } else { self.year };
        let era = year.div_euclid(400);
        let of_era = year - era * 400;
        let of_year = (153 * ((self.month + 9) % 12) + 2) / 5 + self.day - 1;
        era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
    }

    fn from_number(number: i64) -> Self {
        let days = number + 719_468;
        let era = days.div_euclid(146_097);
        let of_era = days - era * 146_097;
        let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year + year / 4 - year / 100);
        let month = (5 * of_year + 2) / 153;
        let day = of_year - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        Self { year: year + era * 400 + i64::from(month <= 2), month, day }
    }

    pub fn later(self, days: i64) -> Self {
        Self::from_number(self.number() + days)
    }

    fn month(self) -> &'static str {
        MONTHS[(self.month - 1).clamp(0, 11) as usize]
    }

    /// Thursday 24 December
    fn long(self) -> String {
        let weekday = WEEKDAYS[self.number().rem_euclid(7) as usize];
        format!("{weekday} {} {}", self.day, self.month())
    }

    /// 24 Dec
    fn short(self) -> String {
        format!("{} {}", self.day, &self.month()[..3])
    }
}

/// One bar a day, also for days without writing, the oldest first.
pub fn bars(days: &[WritingDay], from: Date, count: i64) -> Vec<Bar> {
    let mut sums: HashMap<&str, (u32, u32)> = HashMap::new();
    for day in days {
        let sum = sums.entry(&day.day).or_default();
        *sum = (sum.0 + day.added, sum.1 + day.removed);
    }
    let bar = |at| {
        let day = from.later(at);
        let (added, removed) = sums.get(&day.write()[..]).copied().unwrap_or_default();
        Bar { day, added, removed }
    };
    (0..count).map(bar).collect()
}

/// A round number at or above the largest value.
pub fn ceiling(value: u32) -> u32 {
    if value == 0 {
        return 100;
    }
    let size = 10f64.powi(value.ilog10() as i32);
    let steps = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0].map(|n| (n * size) as u32);
    steps.into_iter().find(|n| *n >= value).unwrap_or(value)
}

pub fn view(t: &Theme, all: &[Bar], goal: u32) -> Option<El> {
    const HIGH: f32 = 116.0;
    let total: u32 = all.iter().map(Bar::net).sum();
    let (first, active) = (all.first()?, all.iter().filter(|bar| bar.net() > 0).count());
    if total == 0 {
        return None;
    }
    let top = ceiling(all.iter().map(Bar::net).max().unwrap_or(0).max(goal));
    let label = |words: String| text(words).font(numeral(T1, NORMAL)).color(t.ink_3);
    let share = |value: u32| value as f32 / top as f32 * HIGH;
    let bars = all.iter().map(|bar| {
        let written = plural(bar.net(), "word");
        let more = match bar.removed {
            0 => String::new(),
            removed => format!(" ({} written, {} taken out)", number(bar.added), number(removed)),
        };
        let fill = el().w_full().max_w(18.0).h(share(bar.net())).corners([3.0, 3.0, 0.0, 0.0]);
        let fill = fill.fill(t.page.mix(t.accent, 0.74)).group_fill(t.ink);
        el().key(format!("day-{}", bar.day.write()))
            .role("img")
            .label(format!("{}: {written}", bar.day.long()))
            .help(format!("{}\n{written}{more}", bar.day.long()))
            .hover_group()
            .grow(1.0)
            .h_full()
            .px(1.5)
            .items_end()
            .justify_center()
            .child(fill)
    });
    let line = |at: f32, words: String, dashed: bool| {
        let rule = el().w_full().h(1.0);
        let rule = if dashed {
            rule.border_sides([1.0, 0.0, 0.0, 0.0], t.ink_3).border_dash(3.0, 3.0)
        } else {
            rule.fill(t.line)
        };
        let words = el().absolute(0.0, -8.0).child(label(words));
        let words = el().pin(None, Some(0.0), Some(-82.0), None).w(74.0).child(words);
        el().pin(Some(0.0), None, Some(0.0), Some(at)).h(1.0).child(rule).child(words)
    };
    let plot = el()
        .w_full()
        .h(HIGH)
        .child(line(HIGH - 1.0, number(top), false))
        .children((goal > 0 && goal < top).then(|| line(share(goal), format!("Goal {}", number(goal)), true)))
        .child(row().w_full().h_full().children(bars))
        .child(el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(1.0).fill(t.line_strong));
    let axis = row().w_full().justify_between().pt(5.0).child(label(first.day.short())).child(label("Today".into()));
    let words = format!("{} on {} in the last {DAYS}.", plural(total, "word"), plural(active as u64, "day"));
    let chart = col().w_full().pt(18.0).pr(82.0).child(plot).child(axis);
    Some(
        col()
            .key("writing-days")
            .role("region")
            .label("Words a day")
            .w_full()
            .child(heading(t, "Words a day", T5))
            .child(quiet(t, &words).font(ui(T3, NORMAL)))
            .child(chart),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(day: &str, added: u32, removed: u32) -> WritingDay {
        WritingDay { day: day.into(), book: "b".into(), added, removed }
    }

    #[test]
    fn days_without_writing_are_filled_in_and_devices_added_up() {
        let days = [day("2026-12-31", 500, 100), day("2026-12-31", 50, 0), day("2027-01-02", 10, 90)];
        let got = bars(&days, Date::read("2026-12-31").unwrap(), 3);
        let got: Vec<(String, u32)> = got.iter().map(|bar| (bar.day.write(), bar.net())).collect();
        assert_eq!(got, [("2026-12-31".into(), 450), ("2027-01-01".into(), 0), ("2027-01-02".into(), 0)]);
    }

    #[test]
    fn the_scale_ends_at_a_round_number() {
        assert_eq!([0, 87, 100, 1204, 2300].map(ceiling), [100, 100, 100, 1500, 2500]);
    }

    #[test]
    fn dates_follow_the_calendar() {
        let date = |text| Date::read(text).unwrap();
        assert_eq!(date("2028-02-28").later(1).write(), "2028-02-29");
        assert_eq!(date("2027-01-10").later(-29).write(), "2026-12-12");
        assert_eq!(
            (date("2026-12-24").long(), date("2026-12-24").short()),
            ("Thursday 24 December".into(), "24 Dec".into())
        );
        assert_eq!(Date::read("soon"), None);
    }
}
