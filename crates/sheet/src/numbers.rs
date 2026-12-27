//! Numbers as text, digit for digit as JavaScript writes them: other devices of the
//! same library may still have the version of the app that runs in a browser, and a
//! sheet has to show the same figures on all of them.

/// So many digits of a number, without its point.
fn exact(n: f64, count: usize) -> String {
    let written = format!("{:.*e}", count - 1, n.abs());
    written.split('e').next().unwrap_or_default().replace('.', "")
}

/// The first digits of a number that lies exactly between two with so many. Rust and
/// JavaScript round these to different sides.
fn tie(n: f64, count: usize) -> Option<String> {
    let is_half = |all: &str| all[count..].starts_with('5') && all[count + 1..].bytes().all(|b| b == b'0');
    let start = exact(n, count.max(16) + 2);
    // Few numbers get this far, and only their last digits can tell.
    (is_half(&start) && is_half(&exact(n, 60))).then(|| start[..count].to_owned())
}

/// The digits of a finite number other than 0, as few as give it back, and the power of ten
/// of the first one.
fn digits(n: f64) -> (String, i32) {
    let written = format!("{:e}", n.abs());
    let (digits, power) = written.split_once('e').unwrap_or((&written, "0"));
    let digits = digits.replace('.', "");
    // Where two are as near, JavaScript takes the even one.
    let is_odd = digits.len() > 15 && digits.bytes().last().is_some_and(|b| b % 2 == 1);
    let even = if is_odd { tie(n, digits.len()).filter(|even| *even < digits) } else { None };
    (even.unwrap_or(digits), power.parse().unwrap_or(0))
}

/// The next whole number, whose digits are given.
fn count_up(digits: &str) -> String {
    let nines = digits.bytes().rev().take_while(|b| *b == b'9').count();
    let (same, _) = digits.split_at(digits.len() - nines);
    let mut same = same.to_owned();
    let last = same.pop().and_then(|c| c.to_digit(10)).unwrap_or(0);
    format!("{same}{}{}", last + 1, "0".repeat(nines))
}

pub fn text(n: f64) -> String {
    if n == 0.0 {
        return "0".into();
    }
    if !n.is_finite() {
        return if n.is_nan() {
            "NaN"
        } else if n > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .into();
    }
    let (digits, power) = digits(n);
    let count = digits.len() as i32;
    let sign = if n < 0.0 { "-" } else { "" };
    let zeros = |n: i32| "0".repeat(n.max(0) as usize);
    match power {
        -6..=-1 => format!("{sign}0.{}{digits}", zeros(-power - 1)),
        0..=20 if power + 1 >= count => format!("{sign}{digits}{}", zeros(power + 1 - count)),
        0..=20 => {
            let (whole, rest) = digits.split_at(power as usize + 1);
            format!("{sign}{whole}.{rest}")
        }
        _ => {
            let (first, rest) = digits.split_at(1);
            let point = if rest.is_empty() { "" } else { "." };
            format!("{sign}{first}{point}{rest}e{}{}", if power < 0 { '-' } else { '+' }, power.abs())
        }
    }
}

/// The number with this many digits, at most 15.
pub fn precise(n: f64, count: usize) -> f64 {
    if n == 0.0 || !n.is_finite() {
        return n;
    }
    let (shortest, power) = digits(n);
    if shortest.len() <= count {
        return n;
    }
    let rounded = match tie(n, count) {
        Some(digits) => format!("{}e{}", count_up(&digits), power + 1 - count as i32),
        None => format!("{:.*e}", count - 1, n.abs()),
    };
    rounded.parse::<f64>().unwrap_or(f64::NAN).copysign(n)
}

/// The number with exactly this many decimals.
pub fn fixed(n: f64, decimals: usize) -> String {
    if !n.is_finite() || n.abs() >= 1e21 {
        return text(n);
    }
    let sign = if n < 0.0 { "-" } else { "" };
    let kept = if n == 0.0 { -1 } else { digits(n).1 + 1 + decimals as i32 };
    if let Some(digits) = usize::try_from(kept).ok().and_then(|kept| tie(n, kept)) {
        let up = format!("{:0>width$}", count_up(&digits), width = decimals + 1);
        let (whole, rest) = up.split_at(up.len() - decimals);
        return format!("{sign}{whole}{}{rest}", if decimals > 0 { "." } else { "" });
    }
    format!("{sign}{:.decimals$}", n.abs())
}

/// Moves the decimal point without the error that multiplying by 0.01 brings.
pub fn scale(n: f64, places: i32) -> f64 {
    if n == 0.0 || !n.is_finite() {
        return n;
    }
    let (digits, power) = digits(n);
    let moved = format!("{digits}e{}", power + 1 - digits.len() as i32 + places);
    moved.parse::<f64>().unwrap_or(f64::NAN).copysign(n)
}

/// To the nearest whole number, and up from the middle between two.
pub fn round(n: f64) -> f64 {
    let near = n.round();
    if n < 0.0 && n - near == 0.5 { near + 1.0 } else { near }
}

/// Excel keeps 15 digits, which hides that 0.1 + 0.2 isn't quite 0.3.
pub fn short(n: f64) -> String {
    text(precise(n, 15)).replace('e', "E")
}

/// What JavaScript counts as white space.
pub fn is_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// The length as JavaScript counts it, for limits that have to be the same everywhere.
pub fn units(text: &str) -> usize {
    if text.is_ascii() { text.len() } else { text.encode_utf16().count() }
}

/// The start of a text, at most this long.
pub fn head(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    let mut left = most;
    let end = text.char_indices().find(|(_, c)| match left.checked_sub(c.len_utf16()) {
        Some(rest) => {
            left = rest;
            false
        }
        None => true,
    });
    end.map_or(text, |(end, _)| &text[..end])
}

/// Reads what was typed as a number: 1,200 and 12.5% and 1e6.
pub fn parse(typed: &str) -> Option<f64> {
    let typed = trim(typed);
    let (rest, percent) = match typed.strip_suffix('%') {
        Some(rest) => (rest.trim_end_matches(is_space), true),
        None => (typed, false),
    };
    let plain = rest.strip_prefix(['+', '-']).unwrap_or(rest);
    let are_digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    let (mantissa, power) = plain.split_once(['e', 'E']).map_or((plain, None), |(m, p)| (m, Some(p)));
    let (whole, decimals) = mantissa.split_once('.').map_or((mantissa, None), |(w, d)| (w, Some(d)));
    let grouped = |whole: &str| {
        let mut groups = whole.split(',');
        let first = groups.next().unwrap_or_default();
        (1..=3).contains(&first.len()) && are_digits(first) && groups.all(|g| g.len() == 3 && are_digits(g))
    };
    let sound = match whole {
        "" => decimals.is_some_and(|d| !d.is_empty()),
        _ if whole.contains(',') => grouped(whole),
        _ => are_digits(whole),
    };
    let raised = |power: &str| {
        let digits = power.strip_prefix(['+', '-']).unwrap_or(power);
        !digits.is_empty() && are_digits(digits)
    };
    if !sound || !decimals.is_none_or(are_digits) || !power.is_none_or(raised) {
        return None;
    }
    let n: f64 = rest.replace(',', "").parse().ok()?;
    // Adding 0 turns -0 into 0.
    n.is_finite().then(|| if percent { scale(n, -2) } else { n } + 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_in_a_browser() {
        // The results come from Node.
        let cases: [(f64, &str); 18] = [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (100.0, "100"),
            (123_456_789_012_345_680.0, "123456789012345680"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (0.000_001, "0.000001"),
            (0.000_000_1, "1e-7"),
            (1.25e-7, "1.25e-7"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (f64::INFINITY, "Infinity"),
            (12.034, "12.034"),
            (134_139_716_625_213.0 + 0.625, "134139716625213.62"),
        ];
        for (n, written) in cases {
            assert_eq!(text(n), written);
        }
    }

    #[test]
    fn halves_are_rounded_away_from_zero() {
        let cases: [(f64, usize, &str); 15] = [
            (0.125, 2, "0.13"),
            (-0.125, 2, "-0.13"),
            (0.5, 0, "1"),
            (1.5, 0, "2"),
            (2.5, 0, "3"),
            (9.5, 0, "10"),
            (0.375, 2, "0.38"),
            (999.875, 2, "999.88"),
            (0.05, 1, "0.1"),
            (1.005, 2, "1.00"),
            (0.03125, 4, "0.0313"),
            (1234.5678, 2, "1234.57"),
            (0.0, 2, "0.00"),
            (7.0, 3, "7.000"),
            (-49_393_412_470_817.0 - 0.5625, 3, "-49393412470817.563"),
        ];
        for (n, decimals, written) in cases {
            assert_eq!(fixed(n, decimals), written, "{n}");
        }
        assert_eq!((precise(1_234_567_890.5, 10), precise(99_999.5, 5)), (1_234_567_891.0, 100_000.0));
        assert_eq!((precise(0.1 + 0.2, 15), precise(1.0 / 3.0, 3), precise(-2.5, 1)), (0.3, 0.333, -3.0));
        assert_eq!((round(-2.5), round(2.5), round(-2.6), round(0.499_999_999_999_999_94)), (-2.0, 3.0, -3.0, 0.0));
        assert_eq!((scale(1.1, -2), scale(0.07, 2), scale(5.0, 400)), (0.011, 7.0, f64::INFINITY));
    }

    #[test]
    fn typed_numbers_are_told_from_text() {
        let some = [
            ("12", 12.0),
            (" -1,234.5 ", -1234.5),
            ("1.", 1.0),
            (".5", 0.5),
            ("+3", 3.0),
            ("12 %", 0.12),
            ("1E3", 1000.0),
            ("1.e2", 100.0),
            ("1,234,567", 1_234_567.0),
        ];
        for (typed, n) in some {
            assert_eq!(parse(typed), Some(n), "{typed}");
        }
        for typed in ["", "-", ".", "%", "1,23", "12,34,567", "1e", "1e+", "0x10", "1 2", "NaN", "inf", "1e999", "١"] {
            assert_eq!(parse(typed), None, "{typed}");
        }
        assert!(parse("-0").is_some_and(f64::is_sign_positive));
        assert_eq!((head("abc", 2), head("黄芳龙", 2), head("😀😀", 3), units("😀a")), ("ab", "黄芳", "😀", 3));
    }
}
