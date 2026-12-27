//! Letters of a text outside of its editor: titles and notes of a book that is read, and samples.

use huangnotes_base::Window;
use huangnotes_base::face::{FACES, Face};
use huangnotes_base::fonts::{self, NORMAL, family};
use huangnotes_base::look::{Look, Paragraphs};
use huangnotes_base::ui::{R1, R2};
use huangnotes_doc::{attr, kind};
use rune::tok::TextStyle;
use rune::{El, Family, Span, col, el, rich, row, text};
use serde_json::Value;

/// How a document is shown.
#[derive(Clone)]
pub struct Prose<'a> {
    pub w: &'a Window,
    pub look: Look,
    /// How wide the page is.
    pub page: f32,
    /// What is printed between scenes. Without it there is a line.
    pub scene: Option<&'a str>,
}

impl<'a> Prose<'a> {
    pub fn new(w: &'a Window, look: Look, page: f32) -> Self {
        Self { w, look, page, scene: None }
    }

    fn em(&self) -> f32 {
        self.look.text_size()
    }

    /// What stays free at both sides of the text.
    pub fn gutter(&self) -> f32 {
        (self.page - self.column()) / 2.0
    }

    pub fn column(&self) -> f32 {
        self.look.text_width(self.page)
    }

    /// Letters of the text, so many times as large.
    pub fn style(&self, times: f32, leading: f32, weight: f32) -> TextStyle {
        let size = self.em() * times;
        let tracking = if self.w.theme.dark { 0.004 * size } else { 0.0 };
        TextStyle {
            family: family(&self.look.face),
            line_height: size * leading,
            tracking,
            ..TextStyle::new(size, weight)
        }
    }

    fn body(&self) -> TextStyle {
        self.style(1.0, self.look.leading, NORMAL)
    }

    /// About how many letters fit on a line of the text, and how high it is.
    pub fn letters_in_line(&self) -> f32 {
        self.column() / (0.45 * self.em())
    }

    pub fn line_height(&self) -> f32 {
        self.em() * self.look.leading
    }

    /// Text in the letters of this look. Those that its font puts together badly come
    /// from the typeface that stands in for it.
    pub fn letters(&self, words: String, spans: Vec<Span>, style: TextStyle) -> El {
        let mut stand_ins: Vec<(std::ops::Range<usize>, Family)> = Vec::new();
        if let Face::Own(own) = &self.look.face
            && own.loose
        {
            let stand_in = family(&Face::Included(&FACES[if own.sans { 5 } else { 0 }]));
            let loose = words.char_indices().filter(|(_, letter)| fonts::is_loose(*letter));
            stand_ins.extend(loose.map(|(at, letter)| (at..at + letter.len_utf8(), stand_in)));
        }
        let out = rich(words, spans).font(style).color(self.w.theme.ink).wrap_anywhere().selectable(true);
        if stand_ins.is_empty() { out } else { out.span_families(stand_ins) }
    }

    pub fn scene_break(&self) -> El {
        let t = &self.w.theme;
        let em = self.em();
        match self.scene {
            Some(sign) => {
                let sign = text(sign.to_owned()).font(self.body()).color(t.ink_2);
                row().w_full().py(em * 1.5).justify_center().child(sign)
            }
            None => el().w_full().py(em * 1.8).child(el().w_full().h(1.0).fill(t.line_strong)),
        }
    }
}

/// The notes at the foot of a text, in the order of their numbers.
pub fn footnotes(doc: &Value) -> Vec<String> {
    let mut all = Vec::new();
    huangnotes_doc::text::walk(doc, &mut |node| {
        if kind(node) == "footnote" {
            all.push(attr(node, "text").as_str().unwrap_or_default().to_owned());
        }
    });
    all
}

/// Two paragraphs, with letters that not every font has.
pub fn sample(w: &Window, look: &Look, short: bool) -> El {
    let t = &w.theme;
    let prose = Prose::new(w, look.clone(), 1000.0);
    let (em, style) = (prose.em(), prose.body());
    let first = if short {
        "The ferry left without her."
    } else {
        "The ferry left without her. She stood on the wet boards and counted the lamps along the far shore, eleven, \
         twelve, until the fog took them one by one."
    };
    let second = "“You could have waited,” she told the water. Đêm ấy trời đổ mưa. 雨下了一夜。";
    let line = |words: &str| {
        let line = prose.letters(words.into(), Vec::new(), style).w_full();
        if look.justify { line.justify() } else { line }
    };
    let second = match look.paragraphs {
        Paragraphs::Indent => line(second).text_indent(em * 1.55),
        Paragraphs::Space => line(second).mt(em * 0.85),
    };
    let (x, y) = if short { (14.0, 10.0) } else { (24.0, 20.0) };
    let base = col().key("sample").w_full().px(x).py(y).radius(R2).border(1.0, t.line).clip_rounded(R1);
    base.child(line(first)).child(second)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn footnotes_are_found_wherever_they_are() {
        let note = |text: &str| json!({ "type": "footnote", "attrs": { "text": text } });
        let doc = json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [{ "type": "text", "text": "One" }, note("a")] },
            { "type": "bulletList", "content": [{ "type": "listItem", "content": [
                { "type": "paragraph", "content": [note("b")] }] }] },
        ] });
        assert_eq!(footnotes(&doc), ["a", "b"]);
    }
}
