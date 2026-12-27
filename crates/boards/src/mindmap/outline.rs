//! Branches as indented text, which other programs understand.

use std::rc::Rc;

use super::model::Topic;

/// One line for each topic, with a tab for every step inwards.
pub fn to_outline(from: &Topic) -> String {
    fn add(from: &Topic, depth: usize, out: &mut Vec<String>) {
        // A topic of several lines goes on one. What was around their ends goes with them.
        let mut lines = from.text.split('\n');
        let mut text = lines.next().unwrap_or_default().to_owned();
        for line in lines {
            text.truncate(text.trim_end().len());
            text = format!("{text} {}", line.trim_start());
        }
        out.push("\t".repeat(depth) + &text);
        from.children.iter().for_each(|child| add(child, depth + 1, out));
    }
    let mut out = Vec::new();
    add(from, 0, &mut out);
    out.join("\n")
}

const TAB: i64 = 4;

/// The text after a bullet or a number, and after a box to tick.
fn without_bullet(line: &str) -> &str {
    let sign = line.strip_prefix(['-', '*', '+', '•', '◦', '▪', '‣', '–']);
    let numbered = || {
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        (1..=3).contains(&digits).then(|| line[digits..].strip_prefix(['.', ')'])).flatten()
    };
    let Some(rest) = sign.or_else(numbered) else { return line };
    let text = rest.trim_start();
    if text.len() == rest.len() {
        return line;
    }
    let ticked = ["[ ]", "[x]", "[X]"].into_iter().find_map(|sign| text.strip_prefix(sign));
    match ticked.map(|rest| (rest, rest.trim_start())) {
        Some((rest, after)) if after.len() < rest.len() => after,
        _ => text,
    }
}

/// How many signs a heading of Markdown begins with, and what it says.
fn heading(line: &str) -> Option<(i64, &str)> {
    let rest = line.trim_start_matches('#');
    let (signs, text) = (line.len() - rest.len(), rest.trim_start());
    ((1..=6).contains(&signs) && text.len() < rest.len()).then_some((signs as i64, text))
}

/// How far a line is from the left.
fn indent(space: &str) -> i64 {
    space.chars().fold(0, |column, c| if c == '\t' { (column / TAB + 1) * TAB } else { column + 1 })
}

/// Reads indented lines, with or without bullets, as branches.
pub fn from_outline(text: &str) -> Vec<Topic> {
    struct Open {
        column: i64,
        topic: Topic,
    }
    fn close(open: &mut Vec<Open>, top: &mut Vec<Topic>) {
        let Some(Open { topic, .. }) = open.pop() else { return };
        match open.last_mut() {
            Some(parent) => parent.topic.children.push(Rc::new(topic)),
            None => top.push(topic),
        }
    }
    let (mut top, mut open) = (Vec::new(), Vec::<Open>::new());
    // Some programs put a mark in front that tells how the text is encoded.
    let text = text.trim_start_matches('\u{FEFF}').replace("\r\n", "\n");
    for raw in text.split(['\n', '\r']) {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        // Headings are above any text.
        let (column, text) = match heading(line) {
            Some((signs, text)) => (signs - 10, text),
            None => (indent(&raw[..raw.len() - raw.trim_start().len()]), without_bullet(line)),
        };
        while open.last().is_some_and(|above| above.column >= column) {
            close(&mut open, &mut top);
        }
        open.push(Open { column, topic: Topic::new(text) });
    }
    while !open.is_empty() {
        close(&mut open, &mut top);
    }
    top
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `a(b c)` for a topic with others inside.
    fn plain(from: &Topic) -> String {
        let inside: Vec<String> = from.children.iter().map(|child| plain(child)).collect();
        if inside.is_empty() { from.text.clone() } else { format!("{}({})", from.text, inside.join(", ")) }
    }

    fn read(text: &str) -> Vec<String> {
        from_outline(text).iter().map(plain).collect()
    }

    #[test]
    fn an_outline_comes_back_the_way_it_went_out() {
        let text = "Harbour\n\tThe pilot\n\t\tMai Trần\n\tThe fog\nThe island";
        let topics = from_outline(text);
        assert_eq!(topics.iter().map(to_outline).collect::<Vec<_>>().join("\n"), text);
        assert_eq!(read(text), ["Harbour(The pilot(Mai Trần), The fog)", "The island"]);
    }

    #[test]
    fn a_topic_of_several_lines_goes_on_one() {
        assert_eq!(to_outline(&Topic::new("one\n  two")), "one two");
        assert_eq!(to_outline(&Topic::new("one \n\n two\nthree")), "one two three");
    }

    #[test]
    fn spaces_tabs_and_uneven_steps_are_read() {
        assert_eq!(read("a\n  b\n     c\n  d\n\te"), ["a(b(c), d(e))"]);
        assert_eq!(read("    a\n  b\nc"), ["a", "b", "c"]);
    }

    #[test]
    fn bullets_numbers_and_boxes_are_dropped() {
        assert_eq!(read("- a\n  * b\n  2. c\n  - [x] d\n• 章"), ["a(b, c, d)", "章"]);
        assert_eq!(read("-5 degrees\n3.14"), ["-5 degrees", "3.14"]);
    }

    #[test]
    fn text_goes_under_the_markdown_heading_above_it() {
        assert_eq!(read("# Book\n## One\n- rain\n  - fog\n## Two\ntext"), ["Book(One(rain(fog)), Two(text))"]);
    }

    #[test]
    fn empty_lines_are_skipped_and_any_line_ending_is_taken() {
        assert_eq!(read("a\r\n\r\n\tb\r\tc\n   \n"), ["a(b, c)"]);
        assert!(read(" \n").is_empty());
    }
}
