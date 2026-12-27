//! Numbers and amounts the way the interface writes them.

pub use huangnotes_doc::text::{Count, count};

/// A whole number, with its thousands apart.
pub fn number(n: impl Into<u64>) -> String {
    let digits = n.into().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

pub fn plural(n: impl Into<u64>, one: &str) -> String {
    let n = n.into();
    if n == 1 { format!("1 {one}") } else { format!("{} {one}s", number(n)) }
}

/// The size of files, as short as it is still useful.
pub fn bytes(n: u64) -> String {
    match n {
        0..1_000_000 => format!("{} KB", n.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{:.1} MB", n as f64 / 1e6),
        _ => format!("{:.2} GB", n as f64 / 1e9),
    }
}

/// Printed pages, at the 250 words publishers count to a page.
pub fn pages(words: u64) -> u64 {
    words.div_ceil(250)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_written_out() {
        assert_eq!([number(7u32), number(1234u32), number(1_234_567u32)], ["7", "1,234", "1,234,567"]);
        assert_eq!(
            (plural(1u32, "note"), plural(0u32, "note"), plural(1200u32, "word")),
            ("1 note".into(), "0 notes".into(), "1,200 words".into())
        );
        assert_eq!([bytes(1), bytes(1_500_000), bytes(2_340_000_000)], ["1 KB", "1.5 MB", "2.34 GB"]);
        assert_eq!((pages(0), pages(250), pages(251)), (0, 1, 2));
    }
}
