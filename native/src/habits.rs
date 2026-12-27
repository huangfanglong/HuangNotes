//! How this computer writes dates and times.

use huangnotes_base::time::Habits;

#[cfg(windows)]
fn pattern(which: u32) -> String {
    use windows::Win32::Globalization::GetLocaleInfoEx;
    use windows::core::PCWSTR;

    let mut room = [0u16; 128];
    // SAFETY: no name stands for the user's own settings, and the text is written into a
    // place whose length is known.
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), which, Some(&mut room)) };
    String::from_utf16_lossy(&room[..usize::try_from(length - 1).unwrap_or(0)])
}

#[cfg(windows)]
pub fn read() -> Habits {
    use windows::Win32::Globalization::{LOCALE_SLONGDATE, LOCALE_SSHORTTIME};
    of(&pattern(LOCALE_SLONGDATE), &pattern(LOCALE_SSHORTTIME))
}

#[cfg(not(windows))]
pub fn read() -> Habits {
    let american = std::env::var("LANG").is_ok_and(|language| language.starts_with("en_US"));
    Habits { day_first: !american, twelve_hours: american }
}

/// From patterns such as `dddd, MMMM d, yyyy` and `h:mm tt`.
#[cfg_attr(not(windows), allow(dead_code))]
fn of(date: &str, time: &str) -> Habits {
    // Four letters are the name of the weekday, not the day.
    let date = date.replace("dddd", "").replace("ddd", "");
    let day_first = match (date.find('d'), date.find('M')) {
        (Some(day), Some(month)) => day < month,
        _ => true,
    };
    Habits { day_first, twelve_hours: time.contains('h') && !time.contains('H') }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_say_what_comes_first() {
        let habits = |date, time| (of(date, time).day_first, of(date, time).twelve_hours);
        assert_eq!(habits("dddd, MMMM d, yyyy", "h:mm tt"), (false, true));
        assert_eq!(habits("dddd, d. MMMM yyyy", "HH:mm"), (true, false));
        assert_eq!(habits("dd MMMM yyyy", "HH:mm"), (true, false));
        assert_eq!(habits("yyyy\u{5e74}M\u{6708}d\u{65e5}", "H:mm"), (false, false));
    }
}
