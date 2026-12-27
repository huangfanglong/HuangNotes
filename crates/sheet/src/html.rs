//! Just enough of HTML to find the cells of a table on the clipboard.

use std::borrow::Cow;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag<'a> {
    /// A comment, or a script with everything in it.
    Hidden,
    /// Its name and what stands behind that.
    Open(&'a str, &'a str),
    Close(&'a str),
}

const HIDDEN: [&str; 4] = ["style", "script", "head", "title"];

fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len()).is_some_and(|own| own.eq_ignore_ascii_case(start))
}

/// The first tag from a place on, and where it stands.
pub fn next_tag(html: &str, from: usize) -> Option<(Tag<'_>, Range<usize>)> {
    let starts = html[from..].match_indices('<').map(|(at, _)| from + at);
    starts.into_iter().find_map(|start| {
        let (tag, length) = tag_at(&html[start..])?;
        Some((tag, start..start + length))
    })
}

/// The tag a text begins with, and its length.
fn tag_at(text: &str) -> Option<(Tag<'_>, usize)> {
    if let Some(end) = text.strip_prefix("<!--").and_then(|inside| inside.find("-->")) {
        return Some((Tag::Hidden, 4 + end + 3));
    }
    let inside = &text[1..];
    let (inside, closes) = inside.strip_prefix('/').map_or((inside, false), |inside| (inside, true));
    let in_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '-');
    let end = inside.find(|c| !in_name(c)).unwrap_or(inside.len());
    let (name, rest) = inside.split_at(end);
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    if !closes && let Some(hidden) = HIDDEN.into_iter().find(|hidden| name.eq_ignore_ascii_case(hidden)) {
        let behind = |(at, _): (usize, &str)| {
            let rest = &text[at + 2..];
            let rest = starts_with(rest, hidden).then(|| rest[hidden.len()..].trim_start())?;
            rest.strip_prefix('>').map(|rest| text.len() - rest.len())
        };
        if let Some(end) = text.match_indices("</").find_map(behind) {
            return Some((Tag::Hidden, end));
        }
    }
    let mut quote = None;
    let end = rest.find(|c| {
        match (quote, c) {
            (Some(open), _) if open == c => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return true,
            _ => {}
        }
        false
    })?;
    let tag = if closes { Tag::Close(name) } else { Tag::Open(name, &rest[..end]) };
    Some((tag, text.len() - rest.len() + end + 1))
}

/// The value of an attribute, or nothing.
pub fn attribute<'a>(attributes: &'a str, wanted: &str) -> &'a str {
    let is_between = |c: char| c.is_whitespace() || c == '/';
    let mut rest = attributes.trim_start_matches(is_between);
    while !rest.is_empty() {
        let (name, behind) = rest.split_at(rest.find(|c| is_between(c) || c == '=').unwrap_or(rest.len()));
        rest = behind.trim_start();
        let mut value = "";
        if let Some(behind) = rest.strip_prefix('=') {
            let behind = behind.trim_start();
            (value, rest) = match behind.chars().next() {
                Some(quote @ ('"' | '\'')) => behind[1..].split_once(quote).unwrap_or((&behind[1..], "")),
                _ => behind.split_at(behind.find(char::is_whitespace).unwrap_or(behind.len())),
            };
        }
        if name.eq_ignore_ascii_case(wanted) {
            return value;
        }
        rest = rest.trim_start_matches(is_between);
    }
    ""
}

fn entity(name: &str) -> Option<Cow<'static, str>> {
    if let Some(number) = name.strip_prefix('#') {
        let hex = number.strip_prefix(['x', 'X']);
        let code = hex.map_or_else(|| number.parse(), |hex| u32::from_str_radix(hex, 16)).ok()?;
        let letter = char::from_u32(code).filter(|c| *c != '\0');
        return Some(letter.map(|c| if c == '\u{a0}' { ' ' } else { c }.to_string()).unwrap_or_default().into());
    }
    let text = match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" | "ensp" | "emsp" | "thinsp" => " ",
        "shy" => "",
        "ndash" => "–",
        "mdash" => "—",
        "lsquo" => "‘",
        "rsquo" => "’",
        "sbquo" => "‚",
        "ldquo" => "“",
        "rdquo" => "”",
        "bdquo" => "„",
        "laquo" => "«",
        "raquo" => "»",
        "hellip" => "…",
        "bull" => "•",
        "middot" => "·",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "deg" => "°",
        "times" => "×",
        "euro" => "€",
        _ => return None,
    };
    Some(text.into())
}

/// Text without its entities. Those that aren't known stay as they are written.
pub fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(10).position(|b| b == b';');
        let known = end.and_then(|end| Some((end + 1, entity(&rest[1..end])?)));
        let (length, letter) = known.unwrap_or((1, "&".into()));
        out.push_str(&letter);
        rest = &rest[length..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_found_among_text() {
        let html = "a < b <!-- <td> --><STYLE>td > x</style ><td title=\"a>b\" class=x>1</TD><br/>";
        let mut found = Vec::new();
        let mut at = 0;
        while let Some((tag, place)) = next_tag(html, at) {
            at = place.end;
            found.push(tag);
        }
        let open = Tag::Open("td", " title=\"a>b\" class=x");
        assert_eq!(found, [Tag::Hidden, Tag::Hidden, open, Tag::Close("TD"), Tag::Open("br", "/")]);
        assert_eq!(next_tag("<a href=\"never closed>", 0), None);
    }

    #[test]
    fn attributes_are_read_however_they_are_written() {
        let all = " Rowspan=2 title='align=left' ALIGN = \"center\" nowrap colspan=\"3\"/";
        let values = ["rowspan", "align", "colspan", "nowrap", "style"].map(|name| attribute(all, name));
        assert_eq!(values, ["2", "center", "3", "", ""]);
    }

    #[test]
    fn entities_become_letters() {
        let text = decode("A&nbsp;&lt;1&gt; &#8211; &#x2014;&#0; &unknown; & &amp;lt; so&shy;ft");
        assert_eq!(text, "A <1> – — &unknown; & &lt; soft");
    }
}
