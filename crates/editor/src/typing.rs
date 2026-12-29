//! What typed letters turn into: printed quotes and dashes, Markdown, and links.

use serde_json::{Value, json};

use crate::change::{Change, Step, Wrap, can_join, find_wrapping};
use crate::edit::Edit;
use crate::model::{Fragment, Kind, Mark, MarkKind, Node, Pos};
use crate::state::{Applied, State};

/// How quotes are written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quotes {
    #[default]
    Curly,
    German,
    French,
    Cjk,
    Straight,
}

impl Quotes {
    pub fn read(name: &str) -> Self {
        match name {
            "german" => Self::German,
            "french" => Self::French,
            "cjk" => Self::Cjk,
            "straight" => Self::Straight,
            _ => Self::Curly,
        }
    }

    fn pair(self, double: bool) -> (&'static str, &'static str) {
        match (self, double) {
            (Self::Curly, true) => ("“", "”"),
            (Self::Curly, false) => ("‘", "’"),
            (Self::German, true) => ("„", "“"),
            (Self::German, false) => ("‚", "‘"),
            (Self::French, true) => ("«\u{202f}", "\u{202f}»"),
            (Self::French, false) => ("‹\u{202f}", "\u{202f}›"),
            (Self::Cjk, true) => ("「", "」"),
            (Self::Cjk, false) => ("『", "』"),
            (Self::Straight, true) => ("\"", "\""),
            (Self::Straight, false) => ("'", "'"),
        }
    }
}

/// How typed letters are printed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Print {
    pub quotes: Quotes,
    pub dashes: bool,
}

impl Default for Print {
    fn default() -> Self {
        Self { quotes: Quotes::Curly, dashes: true }
    }
}

/// After one of these a quote opens.
fn opens(c: char) -> bool {
    c.is_whitespace() || "([{<\u{2014}\u{2013}-/“„«「『‘‚‹\u{fffc}".contains(c)
}

fn is_dash(c: char) -> bool {
    matches!(c, '\u{2014}' | '\u{2013}' | '-')
}

/// What to write instead of a letter, and how many letters before the caret it replaces.
/// `before` is the text of the paragraph up to the caret.
fn printed(typed: char, before: &str, print: Print) -> Option<(&'static str, usize)> {
    let last = before.chars().next_back();
    if matches!(typed, '"' | '\'') && print.quotes != Quotes::Straight {
        // An apostrophe stays one in every style: don't, l’été.
        if typed == '\'' && last.is_some_and(char::is_alphanumeric) {
            return Some(("’", 0));
        }
        let (open, close) = print.quotes.pair(typed == '"');
        // Speech that breaks off ends with a dash: “Couldn’t you—”
        let speaking = before.rfind(open).is_some_and(|at| before.rfind(close).is_none_or(|end| at > end));
        if last.is_some_and(is_dash) && speaking {
            return Some((close, 0));
        }
        return Some((if last.is_none_or(opens) { open } else { close }, 0));
    }
    if !print.dashes {
        return None;
    }
    // Hyphens alone at the start of a line are on the way to a scene break.
    if typed == '-' && last == Some('-') && !before.chars().all(|c| c == '-') {
        return Some(("—", 1));
    }
    if typed == '.' && before.ends_with("..") && !before.ends_with("...") {
        return Some(("…", 2));
    }
    None
}

/// The same for text that arrives in one piece. Nothing if it stays as it is. The number
/// is how many bytes before the caret are replaced.
pub fn print_all(typed: &str, before: &str, print: Print) -> Option<(String, usize)> {
    let (mut out, mut back, mut changed) = (String::new(), 0, false);
    for c in typed.chars() {
        let so_far = [&before[..before.len() - back], &out].concat();
        let Some((text, letters)) = printed(c, &so_far, print) else {
            out.push(c);
            continue;
        };
        changed = true;
        for _ in 0..letters {
            if out.pop().is_none() {
                back += before[..before.len() - back].chars().next_back().map_or(0, char::len_utf8);
            }
        }
        out.push_str(text);
    }
    changed.then_some((out, back))
}

/// What divides words for links: spaces, but quotes and dashes as well.
pub(crate) fn divides(c: char) -> bool {
    c <= ' '
        || matches!(
            c,
            '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'..='\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
        )
}

fn in_code(at: &Pos) -> bool {
    at.parent().kind() == Kind::CodeBlock
}

/// The text of a paragraph up to a position, with a sign for what isn't text.
pub fn text_before(at: &Pos) -> String {
    at.parent().text_between(0, at.offset, "", &|_| "\u{fffc}".into())
}

/// Something typed that turns the text around it into something else.
enum Rule {
    /// What stands between signs gets a mark. The text of the signs before, all of it,
    /// and what stands between them.
    Mark { kind: MarkKind, len: usize, spaces: usize, inner: (usize, usize) },
    /// A line becomes text of another kind.
    Block { kind: Kind, attrs: Value, len: usize },
    /// A line goes into a list or a quote.
    Wrap { kind: Kind, attrs: Value, len: usize, continues: Option<u64> },
    /// The line becomes a sign between scenes.
    Break { len: usize },
}

impl Rule {
    /// With the return key, items of lists are divided after some rules, and before others.
    fn turn(&self) -> usize {
        match self {
            Self::Wrap { kind: Kind::TaskItem, .. } => 0,
            Self::Block { kind: Kind::CodeBlock, .. }
            | Self::Wrap { kind: Kind::OrderedList, .. }
            | Self::Break { .. } => 1,
            _ => 2,
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Mark { len, .. } | Self::Block { len, .. } | Self::Wrap { len, .. } | Self::Break { len } => *len,
        }
    }
}

/// Words between two of the same signs at the end of a text.
fn between(text: &str, sign: &str, kind: MarkKind) -> Option<Rule> {
    let letter = sign.chars().next()?;
    let before = text.strip_suffix(sign)?;
    let start = before.rfind(letter)? + letter.len_utf8();
    let inner = &before[start..];
    let outside = before[..start].strip_suffix(sign)?;
    if inner.trim().is_empty() {
        return None;
    }
    let space = match outside.chars().next_back() {
        Some(c) if c.is_whitespace() => c.len_utf8(),
        Some(_) => return None,
        None => 0,
    };
    let from = outside.len() - space;
    Some(Rule::Mark { kind, len: text.len() - from, spaces: space, inner: (start - from, start - from + inner.len()) })
}

fn code(text: &str) -> Option<Rule> {
    let before = text.strip_suffix('`')?;
    let start = before.rfind('`')? + 1;
    let from = start - 1;
    let inner = &before[start..];
    (!inner.is_empty() && !text[..from].ends_with('`')).then(|| Rule::Mark {
        kind: MarkKind::Code,
        len: text.len() - from,
        spaces: 0,
        inner: (1, 1 + inner.len()),
    })
}

/// A sign at the beginning of a line, followed by a space. Gives the sign.
fn line_start(text: &str) -> Option<&str> {
    let line = text.strip_suffix(char::is_whitespace)?;
    (!line.ends_with(char::is_whitespace)).then(|| line.trim_start())
}

fn fence(text: &str) -> Option<Rule> {
    let line = text.strip_suffix(char::is_whitespace)?;
    let language = line.strip_prefix("```").or_else(|| line.strip_prefix("~~~"))?;
    let language = if language.is_empty() { Value::Null } else { json!(language) };
    let fits = language.as_str().is_none_or(|name| name.bytes().all(|b| b.is_ascii_lowercase()));
    fits.then(|| Rule::Block { kind: Kind::CodeBlock, attrs: json!({ "language": language }), len: text.len() })
}

fn numbered(text: &str) -> Option<Rule> {
    let number = text.strip_suffix(char::is_whitespace)?.strip_suffix('.')?;
    let start: u64 = number.bytes().all(|b| b.is_ascii_digit()).then(|| number.parse().ok())??;
    Some(Rule::Wrap {
        kind: Kind::OrderedList,
        attrs: json!({ "start": start }),
        len: text.len(),
        continues: Some(start),
    })
}

fn heading(text: &str) -> Option<Rule> {
    let signs = text.strip_suffix(char::is_whitespace)?;
    let level = signs.len();
    let fits = (1..=4).contains(&level) && signs.bytes().all(|b| b == b'#');
    fits.then(|| Rule::Block { kind: Kind::Heading, attrs: json!({ "level": level }), len: text.len() })
}

/// What the text before the caret turns into, beginning with what is tried first.
fn rules(text: &str) -> impl Iterator<Item = Rule> {
    let wrap = |sign: &[&str], kind: Kind, attrs: Value| {
        line_start(text).is_some_and(|line| sign.contains(&line)).then_some(Rule::Wrap {
            kind,
            attrs,
            len: text.len(),
            continues: None,
        })
    };
    let done = line_start(text) == Some("[x]");
    let scene = matches!(text, "---" | "—-") || matches!(text.strip_suffix(char::is_whitespace), Some("___" | "***"));
    [
        wrap(&["[]", "[ ]", "[x]", "[(]", "[|]"], Kind::TaskItem, json!({ "checked": done })),
        between(text, "==", MarkKind::Highlight),
        fence(text),
        scene.then_some(Rule::Break { len: text.len() }),
        between(text, "~~", MarkKind::Strike),
        numbered(text),
        between(text, "*", MarkKind::Italic),
        between(text, "_", MarkKind::Italic),
        heading(text),
        code(text),
        wrap(&["-", "+", "*"], Kind::BulletList, Value::Null),
        wrap(&[">"], Kind::Blockquote, Value::Null),
        between(text, "**", MarkKind::Bold),
        between(text, "__", MarkKind::Bold),
    ]
    .into_iter()
    .flatten()
}

/// Takes the signs around some words away and marks the words instead.
pub(crate) fn mark_between(
    e: &mut Edit,
    kind: MarkKind,
    (from, to): (usize, usize),
    (start, end): (usize, usize),
) -> bool {
    let mut forbidden = false;
    e.doc.between(from, to, &mut |node, pos, _| {
        forbidden |=
            pos + node.size() > start && node.marks().iter().any(|mark| mark.kind != kind && mark.kind.excludes(kind));
        true
    });
    if forbidden {
        return false;
    }
    if end < to {
        e.delete(end, to);
    }
    if start > from {
        e.delete(from, start);
    }
    e.add_mark(from, from + end - start, &Mark::new(kind));
    true
}

fn apply(rule: &Rule, e: &mut Edit, from: usize, to: usize) -> bool {
    match rule {
        Rule::Mark { kind, spaces, inner: (start, end), .. } => {
            if !mark_between(e, *kind, (from + spaces, to), (from + start, from + end)) {
                return false;
            }
            e.unstore_mark(*kind);
        }
        Rule::Block { kind, attrs, .. } => {
            let start = e.doc.resolve(from);
            let depth = start.depth();
            let (index, after) = (start.index(depth - 1), start.index_after(depth - 1));
            if !start.node(depth - 1).can_replace_with(index, after, *kind) {
                return false;
            }
            e.delete(from, to);
            e.set_block(from, from, *kind, &|_| attrs.clone());
        }
        Rule::Wrap { kind, attrs, continues, .. } => {
            e.delete(from, to);
            let start = e.doc.resolve(from);
            let Some(range) = start.block_range(&start, &|_| true) else { return false };
            let Some(wraps) = find_wrapping(&range, Wrap { kind: *kind, attrs: attrs.clone() }, &range) else {
                return false;
            };
            e.wrap(&range, &wraps);
            let before = e.doc.resolve(from - 1).node_before();
            let joins = |before: &Node| {
                let Some(number) = continues else { return true };
                let plain = matches!(before.attrs().get("type").as_str(), None | Some("1"));
                plain && before.len() as u64 + before.attrs().get("start").as_u64().unwrap_or(1) == *number
            };
            if before.is_some_and(|before| before.kind() == *kind && joins(&before)) && can_join(&e.doc, from - 1) {
                e.join(from - 1, 1);
            }
        }
        Rule::Break { .. } => {
            let since = e.steps.len();
            e.insert(from - 1, Node::new(Kind::HorizontalRule, Fragment::default()));
            let (from, to) = (e.moved(from, true, since), e.moved(to, true, since));
            e.delete(from, to);
        }
    }
    e.changed()
}

/// How many letters before the caret are looked at. What is longer than that stays as it is.
const SEEN: usize = 500;

/// How far back from a position there is text and nothing else, such as a footnote.
fn only_text_before(at: &Pos) -> usize {
    let mut begin = 0;
    at.parent().between(0, at.offset, &mut |node, pos, _| {
        if !node.is_text() {
            begin = pos + node.size();
        }
        false
    });
    at.offset - begin
}

/// Turns the text before the caret into something else, with what was typed in place of
/// what is between two positions. With `enter`, this isn't written but counts as a space.
fn run_rules(state: &mut State, from: usize, to: usize, typed: &str, enter: Option<usize>) -> Option<Applied> {
    let at = state.doc().resolve(from);
    let beside = at.node_before().or_else(|| at.node_after());
    if in_code(&at) || beside.is_some_and(|node| node.marks().has(MarkKind::Code)) {
        return None;
    }
    let mut text = at.parent().text_between(0, at.offset, "", &|node| {
        if node.kind() == Kind::HardBreak { "\n".into() } else { "\u{fffc}".into() }
    });
    // Places are counted in bytes, and many letters have several. A text cut inside of one would
    // end the app, so this counts letters.
    if let Some((begin, _)) = text.char_indices().rev().nth(SEEN - 1) {
        text.drain(..begin);
    }
    text.push_str(typed);
    let only_text = only_text_before(&at);
    for rule in rules(&text).filter(|rule| enter.is_none_or(|turn| rule.turn() == turn)) {
        // What is written at once can hold more than what is turned.
        let Some(start) = (from + typed.len()).checked_sub(rule.len()) else { continue };
        // Anything else takes one place, but its sign is longer, so the start would be wrong.
        if from.saturating_sub(start) > only_text {
            continue;
        }
        let mut written = state.edit();
        if enter.is_none() {
            written.write_at(typed, from, to);
        }
        let end = if enter.is_some() { to } else { from + typed.len() };
        let mut edit = State::fresh(&mut written);
        if !apply(&rule, &mut edit, start, end) {
            continue;
        }
        let mut before = None;
        if enter.is_none() {
            let doc = written.doc.clone();
            let applied = state.apply(written);
            if *state.doc() != doc {
                return Some(applied);
            }
            before = Some(applied);
        }
        edit.time = state.now();
        edit.begin();
        edit.typed = Some((from, end, typed.into()));
        let mut applied = state.apply(edit);
        if let Some(mut before) = before {
            before.change.extend(&applied.change);
            applied.change = before.change;
        }
        return Some(applied);
    }
    None
}

/// Writes text at the caret, as it is printed and with what Markdown makes of it.
pub fn write(state: &mut State, text: &str, print: Print) -> Applied {
    let mut edit = state.edit();
    let (from, to) = edit.selected();
    let at = state.doc().resolve(from);
    if !in_code(&at)
        && !at.marks().has(MarkKind::Code)
        && let Some((better, back)) = print_all(text, &text_before(&at), print)
    {
        edit.write_at(&better, from - back, to);
        return state.apply(edit);
    }
    if at.parent().kind().is_textblock() && edit.selection().is_text() {
        if let Some(applied) = run_rules(state, from, to, text, None) {
            return applied;
        }
        edit.write_at(text, from, to);
    } else {
        edit.write(text);
    }
    state.apply(edit)
}

/// Sees what an input method has written as if it had been typed.
pub fn settle(state: &mut State) -> Option<Applied> {
    let cursor = state.selection().cursor()?;
    run_rules(state, cursor, cursor, "", None)
}

/// What the return key turns the text before it into, such as a fence into a code block.
/// The rules take turns, as `turn` says.
pub(crate) fn enter(state: &mut State, turn: usize) -> Option<Applied> {
    let cursor = state.selection().cursor()?;
    run_rules(state, cursor, cursor, "\n", Some(turn))
}

/// Takes back what was made of the letters typed last, and leaves the letters.
pub fn undo_rule(e: &mut Edit, made: &Change, (from, to, text): &(usize, usize, String)) -> bool {
    for (step, doc) in made.steps.iter().zip(&made.docs).rev() {
        e.try_step(step.invert(doc));
    }
    if text.is_empty() {
        e.delete(*from, *to);
    } else {
        let marks = e.doc.resolve(*from).marks();
        e.replace_with(*from, *to, Node::text_with(text.clone(), marks));
    }
    true
}

/// Which addresses can be followed.
pub fn is_link(address: &str) -> bool {
    let address = address.to_ascii_lowercase();
    ["http://", "https://", "mailto:", "note:"]
        .iter()
        .any(|scheme| address.strip_prefix(scheme).is_some_and(|rest| !rest.is_empty()))
}

/// Whether all of a word is an address, and not only a part of it.
pub(crate) fn is_address(word: &str) -> bool {
    let ends = word.ends_with(|c: char| c.is_alphanumeric() || "/#=&%_-+~*$@".contains(c));
    let mail = word.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mailto:"));
    is_link(word)
        && (ends || is_balanced(word))
        && (!mail || word.split_once('@').is_some_and(|(_, host)| host.contains('.')))
}

/// Whether it ends with a bracket that was opened in it, as in many addresses of Wikipedia.
fn is_balanced(word: &str) -> bool {
    let count = |c: char| word.chars().filter(|other| *other == c).count();
    word.ends_with(')') && count('(') == count(')')
}

/// Makes links of addresses once a space or a new line follows. Takes links off spaces
/// that were written behind them.
pub(crate) fn link_addresses(e: &mut Edit, made: &Change, undone: bool) {
    let doc = e.doc.clone();
    if !undone {
        let mut written = Vec::new();
        for (i, step) in made.steps.iter().enumerate() {
            if let Step::Replace { from, slice, .. } = step
                && slice.size() > 0
            {
                let (from, to) = (made.moved(*from, true, i + 1), made.moved(from + slice.size(), false, i + 1));
                if from < to {
                    written.push((from, to));
                }
            }
        }
        written.sort_by_key(|(_, to)| std::cmp::Reverse(*to));
        for (from, to) in written {
            unlink_space(e, from, to);
        }
    }
    for (from, to) in changed_ranges(made) {
        let mut texts = Vec::new();
        doc.between(from, to, &mut |node, pos, _| {
            if node.kind().is_textblock() {
                texts.push((node.clone(), pos));
            }
            !node.kind().is_textblock()
        });
        let Some((node, pos)) = texts.first() else { continue };
        let space = |_: &Node| " ".to_owned();
        let before = if texts.len() > 1 {
            node.text_between(0, node.content().size(), "", &space)
        } else {
            if !doc.text_between(from, to, " ", &space).ends_with(divides) {
                continue;
            }
            node.text_between(0, to.saturating_sub(pos + 1).min(node.content().size()), "", &space)
        };
        let Some(word) = before.split(divides).rfind(|word| !word.is_empty()) else { continue };
        let start = pos + 1 + before.rfind(word).expect("it was found there");
        let inner = ["()", "[]"].iter().find_map(|pair| word.strip_prefix(&pair[..1])?.strip_suffix(&pair[1..]));
        let (link, start) = match inner.filter(|inner| is_address(inner)) {
            Some(inner) => (inner, start + 1),
            None if is_address(word) => (word, start),
            None => continue,
        };
        let end = start + link.len();
        link_between(e, start, end, link);
    }
}

/// Makes a link of an address, unless it is one already or part of some code.
pub(crate) fn link_between(e: &mut Edit, from: usize, to: usize, address: &str) {
    let mut free = true;
    e.doc.between(from, to, &mut |node, _, _| {
        free &= !node.marks().has(MarkKind::Code) && !node.marks().has(MarkKind::Link);
        true
    });
    if free {
        e.add_mark(from, to, &Mark::with(MarkKind::Link, &json!({ "href": address })));
    }
}

fn unlink_space(e: &mut Edit, from: usize, to: usize) {
    let end = e.doc.resolve(to);
    if !end.node_before().is_some_and(|node| node.is_text()) {
        return;
    }
    let written = e.doc.text_between(from, to, "\u{fffc}", &|_| "\u{fffc}".into());
    let space = written.len() - written.trim_end_matches(divides).len();
    if space == 0 {
        return;
    }
    let from = to - space;
    let mut links = Vec::new();
    e.doc.between(from, to, &mut |node, _, _| {
        links.extend(node.marks().find(MarkKind::Link).cloned());
        true
    });
    if links.is_empty() || end.node_after().is_some_and(|node| links.iter().any(|link| node.marks().contains(link))) {
        return;
    }
    let stored = e.stored().cloned();
    e.remove_mark(from, to, MarkKind::Link);
    e.store(stored);
    let selection = e.selection();
    if selection.is_empty(&e.doc) && selection.from(&e.doc) == to {
        e.unstore_mark(MarkKind::Link);
    }
}

/// What a change covers in the document that came out of it, without parts of the same.
fn changed_ranges(made: &Change) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = Vec::new();
    for (i, map) in made.mapping.maps().iter().enumerate() {
        let mut own = Vec::new();
        map.for_each(&mut |old, _| own.push(old));
        if own.is_empty()
            && let Step::AddMark { from, to, .. } | Step::RemoveMark { from, to, .. } = &made.steps[i]
        {
            own.push((*from, *to));
        }
        for (from, to) in own {
            let range = (made.moved(from, false, i), made.moved(to, true, i));
            if !all.contains(&range) {
                all.push(range);
            }
        }
    }
    let inside = |a: &(usize, usize), b: &(usize, usize)| a != b && a.0 >= b.0 && a.1 <= b.1;
    all.iter().filter(|a| !all.iter().any(|b| inside(a, b))).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{Press, press};

    /// Has letters of one, two and three bytes. Typed with plain signs, it is printed like this.
    const PRINTED: &str = "“Cơn mưa đã tạnh,” bà nói — ‘và không ai trên cầu tàu còn nhớ vì sao những chiếc \
                           thuyền vẫn bị buộc lại…’ ";

    /// The caret at the end of a paragraph.
    fn behind(content: Value) -> State {
        let doc = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": content }] });
        let mut state = State::new(Node::read(&doc).unwrap());
        let end = state.doc().content().size() - 1;
        let mut edit = state.edit();
        edit.caret(end);
        state.apply(edit);
        state
    }

    fn words(text: &str) -> Value {
        json!({ "type": "text", "text": text })
    }

    fn typed(state: &mut State, text: &str) {
        text.chars().for_each(|letter| drop(write(state, &letter.to_string(), Print::default())));
    }

    #[test]
    fn a_paragraph_can_be_long_in_any_language() {
        let plain = PRINTED.replace(['“', '”'], "\"").replace(['‘', '’'], "'").replace('—', "--").replace('…', "...");
        let mut state = behind(json!([]));
        for _ in 0..12 {
            for letter in plain.chars() {
                typed(&mut state, &letter.to_string());
                // The return key looks at what stands before it as well.
                press(&mut state.clone(), Press::Enter);
            }
        }
        assert_eq!(state.doc().all_text(), PRINTED.repeat(12));
    }

    #[test]
    fn signs_are_seen_after_a_long_text_and_around_one() {
        let bold = |state: &State| {
            let mut found = String::new();
            state.doc().descendants(&mut |node, _, _| {
                found += node.text().filter(|_| node.marks().has(MarkKind::Bold)).unwrap_or_default();
                true
            });
            found
        };
        // So many letters are far more bytes, and it is the letters that count.
        let passage: String = PRINTED.chars().cycle().take(SEEN - 10).collect::<String>().trim().into();
        assert!(passage.len() > SEEN + 100);
        for words_between in ["đậm", passage.as_str()] {
            let mut state = behind(json!([words(&PRINTED.repeat(8))]));
            typed(&mut state, &format!("**{words_between}**"));
            assert_eq!(bold(&state), words_between);
        }
    }

    #[test]
    fn signs_around_more_than_text_stay() {
        // A footnote is one place in the text, but its sign has the length of three.
        for before in ["so ", "là ", "sự ", "“"] {
            let footnote = json!({ "type": "footnote", "attrs": { "text": "a" } });
            let mut state = behind(json!([words(&format!("{before}**đậm")), footnote, words("nữa*")]));
            typed(&mut state, "*");
            assert_eq!(state.doc().all_text(), format!("{before}**đậmnữa**"));
        }
    }
}
