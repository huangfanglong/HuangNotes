//! Prose as writers put it into Markdown files. They end a paragraph with one
//! line break or indent its first line, and Markdown makes one paragraph of the
//! first and code of the second. It takes what stands right above `---` for a
//! heading, and all that follows `~~~` for code.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};

use crate::outline::{is_opener, is_ornamental};
use crate::text::is_cjk;

/// This goes in place of a range of the source.
type Edit = (Range<usize>, &'static str);

/// What stands in a source outside of lists and quotes.
#[derive(Default)]
struct Survey {
    paragraphs: usize,
    /// Where a paragraph follows another one after an empty line.
    gaps: Vec<usize>,
    after_paragraph: bool,
    /// Line breaks in the paragraphs.
    breaks: Vec<Range<usize>>,
    /// Code that nothing but its indent marks.
    indented: Vec<Range<usize>>,
    /// Code between two lines of `~~~`.
    fenced: Vec<Range<usize>>,
    /// Headings that a line below them marks, with that line.
    underlined: Vec<Range<usize>>,
}

/// Sets paragraphs and scene breaks apart in the way that Markdown knows.
pub(super) fn separate(source: &str, options: Options) -> String {
    // A scene that ends right above `---` is one long heading until this is done.
    let source = apply(source, part_scenes(source, &survey(source, options)));
    apply(&source, part_paragraphs(&source, &survey(&source, options)))
}

fn apply(source: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|(range, _)| (range.start, range.end));
    let mut out = String::with_capacity(source.len() + edits.len() * 2);
    let mut from = 0;
    for (range, text) in edits {
        out.push_str(&source[from..range.start]);
        out.push_str(text);
        from = range.end;
    }
    out + &source[from..]
}

fn survey(source: &str, options: Options) -> Survey {
    let mut out = Survey::default();
    let (mut depth, mut in_paragraph) = (0usize, false);
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    in_paragraph = tag == Tag::Paragraph;
                    out.note(tag, range, source);
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::Rule | Event::Html(_) if depth == 0 => out.after_paragraph = false,
            // Deeper ones are inside emphasis or a link, which cannot be cut.
            Event::SoftBreak if depth == 1 && in_paragraph => out.breaks.push(range),
            _ => {}
        }
    }
    out
}

impl Survey {
    fn note(&mut self, tag: Tag, range: Range<usize>, source: &str) {
        let starts_with = |sign: char| source[range.clone()].starts_with(sign);
        let after_paragraph = std::mem::replace(&mut self.after_paragraph, tag == Tag::Paragraph);
        match tag {
            Tag::Paragraph => {
                self.paragraphs += 1;
                self.gaps.extend(after_paragraph.then_some(range.start));
            }
            Tag::Heading { .. } if !starts_with('#') => self.underlined.push(range),
            Tag::CodeBlock(CodeBlockKind::Indented) => self.indented.push(range),
            Tag::CodeBlock(CodeBlockKind::Fenced(name)) if name.is_empty() && starts_with('~') => {
                self.fenced.push(range);
            }
            _ => {}
        }
    }

    /// Whether every line is a paragraph. In wrapped text most lines end in the
    /// middle of a sentence, and writers who give each sentence a line of its
    /// own have few in a paragraph.
    fn has_a_paragraph_to_a_line(&self, source: &str) -> bool {
        let all = self.breaks.len();
        let ended = self.breaks.iter().filter(|range| ends_sentence(&source[..range.start])).count();
        let spoken = self.breaks.iter().filter(|range| is_speech(source[range.end..].trim_start())).count();
        all > 0 && ended * 10 >= all * 7 && (all > 3 && all >= self.paragraphs * 4 || spoken * 5 >= all)
    }
}

/// Whether a line looks like fiction: “Yes.”, — Yes, Lan: Yes, or any Chinese.
fn is_speech(line: &str) -> bool {
    let speaker = line.lines().next().and_then(|line| line.split_once(": ")).map(|(name, _)| name);
    let is_name = |name: &str| name.starts_with(char::is_uppercase) && name.split(' ').count() < 4;
    line.starts_with(|c: char| "“\"‘'«„—–-「『".contains(c) || is_cjk(c)) || speaker.is_some_and(is_name)
}

fn part_scenes(source: &str, survey: &Survey) -> Vec<Edit> {
    let mut edits: Vec<Edit> = Vec::new();
    for range in &survey.underlined {
        let text = source[range.clone()].trim_end();
        if let Some((title, _)) = text.rsplit_once('\n')
            && ends_scene(title.trim())
        {
            let at = range.start + title.len() + 1;
            edits.push((at..at, "\n"));
        }
    }
    for range in &survey.fenced {
        let text = source[range.clone()].trim_end();
        let lines: Vec<&str> = text.lines().collect();
        let is_closed = lines.len() > 1 && lines[lines.len() - 1].trim_start().starts_with("~~~");
        let (first, last) = (lines[0].len(), if is_closed { lines[lines.len() - 1].len() } else { 0 });
        if !are_sentences(&lines[1..lines.len() - usize::from(is_closed)].join("\n")) {
            continue;
        }
        edits.push((range.start..range.start + first, "\n* * *\n"));
        if is_closed {
            let end = range.start + text.len();
            edits.push((end - last..end, "\n* * *\n"));
        }
    }
    edits
}

fn part_paragraphs(source: &str, survey: &Survey) -> Vec<Edit> {
    let mut edits: Vec<Edit> = Vec::new();
    let is_line = survey.has_a_paragraph_to_a_line(source);
    if is_line {
        // An empty line is more than the usual gap here, most often a new scene.
        edits.extend(survey.gaps.iter().map(|&at| (at..at, "&nbsp;\n\n")));
    }
    for range in &survey.breaks {
        let next = &source[range.end..];
        let ended = ends_sentence(&source[..range.start]);
        let runs_on = !ended && next.trim_start().starts_with(char::is_lowercase);
        let is_indented = next.starts_with(['\t', '\u{3000}']) || indent(next) > 1 && ended;
        if is_indented || is_line && !runs_on {
            start_paragraph(source, range.end, "\n", &mut edits);
        }
    }
    for range in &survey.indented {
        let start = source[..range.start].rfind('\n').map_or(0, |at| at + 1);
        // A paragraph that goes on right below had only its first line indented.
        let goes_on = source[range.start..range.end].ends_with('\n')
            && source[range.end..].lines().next().is_some_and(|line| !line.trim().is_empty());
        let text = &source[start..range.end];
        if !(are_sentences(text) || goes_on && !has_signs(text)) {
            continue;
        }
        let mut at = start;
        for line in text.split_inclusive('\n') {
            if !line.trim().is_empty() {
                let is_apart = source[..at].lines().next_back().is_none_or(|before| before.trim().is_empty());
                start_paragraph(source, at, if is_apart { "" } else { "\n" }, &mut edits);
            }
            at += line.len();
        }
    }
    edits
}

/// Makes the line at `at` the first of a paragraph, whatever it begins with. A
/// dash opens speech in many languages, and a year is no number of a list.
fn start_paragraph(source: &str, at: usize, gap: &'static str, edits: &mut Vec<Edit>) {
    let start = at + indent(&source[at..]);
    edits.push((at..start, gap));
    let line = source[start..].lines().next().unwrap_or("");
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let sign = &line[digits..];
    let is_list = sign.starts_with(if digits > 0 { ['.', ')'] } else { ['-', '-'] });
    if is_list && sign[1..].starts_with([' ', '\t']) && !is_ornamental(line) {
        edits.push((start + digits..start + digits, "\\"));
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

fn ends_sentence(text: &str) -> bool {
    let text = text.trim_end().trim_end_matches(['*', '_']);
    text.ends_with(|c: char| ".!?…:\"”'’»)—–。！？：」』）～".contains(c))
}

/// Whether the lines above `---` are the end of a scene and not a heading.
fn ends_scene(title: &str) -> bool {
    let is_question = title.ends_with(['?', '!', ')']);
    let is_text = title.contains('\n') || title.chars().count() > 80 || ends_sentence(title) && !is_question;
    is_text && !is_opener(title)
}

/// Whether most lines are sentences, or stand between them.
fn are_sentences(text: &str) -> bool {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let (mut fit, mut all) = (0, 0);
    for line in lines {
        all += 1;
        fit += usize::from(ends_sentence(line) || is_opener(line) || is_ornamental(line));
    }
    all > 0 && fit * 2 >= all && !has_signs(text)
}

/// Whether a text has the signs that code is full of.
fn has_signs(text: &str) -> bool {
    let signs = text.chars().filter(|&c| "{}[]<>=;|\\/$@+%^`".contains(c)).count();
    signs * 40 > text.chars().filter(|c| c.is_alphabetic()).count()
}
