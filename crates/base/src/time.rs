//! Times the way people say them, by the clock on the wall.

use std::sync::OnceLock;

use chrono::{DateTime, Datelike, Local, TimeZone};

use crate::words::plural;

const DAY: i64 = 86_400_000;

pub fn now() -> i64 {
    Local::now().timestamp_millis()
}

fn local(ms: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms).single().unwrap_or_default()
}

/// How the writer's computer writes days and hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Habits {
    /// The day comes before the month, as nearly everywhere but in America.
    pub day_first: bool,
    /// Hours are counted to twelve, twice a day.
    pub twelve_hours: bool,
}

static HABITS: OnceLock<Habits> = OnceLock::new();

/// Tells once, before anything is shown, how the system is set.
pub fn follow(habits: Habits) {
    let _ = HABITS.set(habits);
}

fn habits() -> Habits {
    HABITS.get().copied().unwrap_or(Habits { day_first: true, twelve_hours: false })
}

fn day(at: &DateTime<Local>, year: bool) -> String {
    let form = match (habits().day_first, year) {
        (true, false) => "%-d %B",
        (true, true) => "%-d %B %Y",
        (false, false) => "%B %-d",
        (false, true) => "%B %-d, %Y",
    };
    at.format(form).to_string()
}

pub fn clock_time(ms: i64) -> String {
    local(ms).format(if habits().twelve_hours { "%-I:%M %p" } else { "%H:%M" }).to_string()
}

pub fn date_time(ms: i64) -> String {
    format!("{}, {}", day(&local(ms), true), clock_time(ms))
}

/// The writer's date, as the core counts days.
pub fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn ago(ms: i64, now: i64) -> String {
    let minutes = (now - ms + 30_000).div_euclid(60_000);
    match minutes {
        ..1 => "just now".into(),
        1..60 => format!("{} ago", plural(minutes as u64, "minute")),
        _ if minutes < 60 * 24 && local(ms).day() == local(now).day() => format!("at {}", clock_time(ms)),
        _ => day_of(ms, now),
    }
}

/// Today, yesterday, or the date.
pub fn day_of(ms: i64, now: i64) -> String {
    let (then, today) = (local(ms), local(now));
    match (today.date_naive() - then.date_naive()).num_days() {
        1 => "yesterday".into(),
        ..1 => "today".into(),
        _ => day(&then, then.year() != today.year()),
    }
}

/// How long something stays until its time is up.
pub fn left(until: i64, now: i64) -> Option<String> {
    let days = (until - now + DAY - 1).div_euclid(DAY);
    (days > 0).then(|| format!("{} left", plural(days as u64, "day")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_said_in_words() {
        let noon = Local.with_ymd_and_hms(2026, 12, 26, 12, 0, 0).unwrap().timestamp_millis();
        let minutes = |n: i64| noon - n * 60_000;
        assert_eq!(
            [ago(noon, noon), ago(minutes(1), noon), ago(minutes(20), noon)],
            ["just now", "1 minute ago", "20 minutes ago"]
        );
        assert_eq!([ago(minutes(180), noon), ago(minutes(60 * 20), noon)], ["at 09:00", "yesterday"]);
        assert_eq!([day_of(noon - 3 * DAY, noon), day_of(noon - 400 * DAY, noon)], ["23 December", "21 November 2025"]);
        assert_eq!(
            (left(noon + DAY / 2, noon), left(noon + 3 * DAY, noon), left(noon, noon)),
            (Some("1 day left".into()), Some("3 days left".into()), None)
        );
    }
}
