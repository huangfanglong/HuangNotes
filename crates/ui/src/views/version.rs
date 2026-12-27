//! An earlier version of a note, in place of its text: what has changed since, or all of
//! it as it was.

use huangnotes_base::fonts::{NORMAL, STRONG, T2, T3, ui};
use huangnotes_base::time::date_time;
use huangnotes_base::types::{Kind, Revision};
use huangnotes_base::ui::{On, Solid, icon_button, icon_text_button, line, quiet, segment, segments};
use huangnotes_base::{Id, Window, api, attempt, with};
use rune::{Cx, El, Tx, col, el, row, text};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::editors::{self, Around, Still, StillSetting, Tone, Toned};
use crate::state::session::{self, Session};
use crate::state::workspace::workspace_mut;
use crate::views::history::reason;
use crate::views::note::SCENE_BREAK;
use crate::views::parts::scroller;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Op {
    Same,
    Add,
    Del,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Part {
    op: Op,
    text: String,
}

/// A paragraph, or what else stands in a text by itself, compared with the text now.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "change", rename_all = "lowercase")]
enum Block {
    Same { block: Value },
    Added { block: Value },
    Removed { block: Value },
    Edited { spans: Vec<Part> },
}

pub struct VersionPage {
    session: Id<Session>,
    version: Revision,
    /// All of it as it was, instead of the changes.
    whole: bool,
    blocks: Option<Vec<Block>>,
    doc: Option<Value>,
    /// The text that is shown, whichever of the two it is.
    text: Option<Still>,
}

/// Opens the version that is to be shown, and lets go of the one before.
pub fn follow(w: &mut Window, page: &mut Option<Id<VersionPage>>, session: Id<Session>, version: Option<Revision>) {
    let open = page.and_then(|id| w.get(id)).map(|page| &page.version.id);
    if open == version.as_ref().map(|version| &version.id) {
        if let Some((text, setting)) = page.and_then(|id| Some((w.get(id)?.text?, setting(w, id)?))) {
            text.set(w, setting);
        }
        return;
    }
    if let Some(old) = page.take() {
        close(w, old);
    }
    let Some(version) = version else { return };
    let revision = version.id.clone();
    let prose = w.get(session).is_some_and(|session| session.kind() == Some(Kind::Text));
    let id = w.add(VersionPage { session, version, whole: false, blocks: None, doc: None, text: None });
    *page = Some(id);
    attempt(async move {
        session::flush(session).await;
        let args = json!({ "id": revision });
        let blocks: Vec<Block> = if prose { api::call("history.compare", args.clone()).await? } else { Vec::new() };
        let doc: Value = api::call("history.get", args).await?;
        with(move |w, _| {
            if let Some(page) = w.get_mut(id) {
                (page.blocks, page.doc) = (Some(blocks), Some(doc));
            }
            set(w, id);
        })
        .await;
        Ok(())
    });
}

pub fn close(w: &mut Window, id: Id<VersionPage>) {
    if let Some(text) = w.remove(id).and_then(|page| page.text) {
        text.close(w);
    }
}

fn setting(w: &Window, id: Id<VersionPage>) -> Option<StillSetting> {
    let session = w.get(w.get(id)?.session)?;
    let scene = session.chapter().then(|| session.meta.text("sceneBreak").unwrap_or(SCENE_BREAK).to_owned());
    let language = session.language().map(str::to_owned);
    Some(StillSetting { look: session.look(w), scene_break: scene, language, first_note: 1, deeper: 0 })
}

/// Sets the text that is to be shown.
fn set(w: &mut Window, id: Id<VersionPage>) {
    let Some((page, setting)) = w.get(id).zip(setting(w, id)) else { return };
    let is_text = w.get(page.session).is_some_and(|session| session.kind() == Some(Kind::Text));
    let shown = match (&page.doc, &page.blocks) {
        _ if !is_text => None,
        (Some(doc), _) if page.whole => Some((doc.clone(), Vec::new())),
        (_, Some(blocks)) if !page.whole => compare(blocks),
        _ => None,
    };
    let (old, name) = (page.text, page.version.id.clone());
    let new = shown.map(|(doc, toned)| {
        let text = Still::open(w, &name, &doc, setting);
        text.tint(w, &toned);
        text
    });
    if let Some(page) = w.get_mut(id) {
        page.text = new;
    }
    if let Some(old) = old {
        old.close(w);
    }
}

/// What is shown of a comparison. Long stretches without a change shrink to their first
/// and last paragraph.
#[derive(Debug, PartialEq)]
enum Piece<'a> {
    Block(&'a Block),
    Skipped(usize),
}

fn shorten(blocks: &[Block]) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < blocks.len() {
        let same = blocks[at..].iter().take_while(|block| matches!(block, Block::Same { .. })).count();
        let run = &blocks[at..at + same];
        let head = usize::from(at > 0);
        let tail = usize::from(at + same < blocks.len());
        if run.len() > head + tail + 2 {
            out.extend(run[..head].iter().map(Piece::Block));
            out.push(Piece::Skipped(run.len() - head - tail));
            out.extend(run[run.len() - tail..].iter().map(Piece::Block));
        } else {
            out.extend(run.iter().map(Piece::Block));
        }
        at += same;
        if let Some(block) = blocks.get(at) {
            out.push(Piece::Block(block));
            at += 1;
        }
    }
    out
}

fn restore(w: &mut Window, id: Id<VersionPage>) {
    let Some(page) = w.get(id) else { return };
    let (session, version) = (page.session, page.version.id.clone());
    attempt(async move {
        session::flush(session).await;
        api::tell("history.restore", json!({ "id": version })).await?;
        with(|w, _| {
            w.toast("The older version is back. The one you had is in the history.");
            workspace_mut(w).pane_mut().version = None;
        })
        .await;
        Ok(())
    });
}

/// A comparison as one text, and what is different in it. Nothing if nothing is.
fn compare(blocks: &[Block]) -> Option<(Value, Vec<Toned>)> {
    if blocks.iter().all(|block| matches!(block, Block::Same { .. })) {
        return None;
    }
    let paragraph = |words: &str, align: Value| {
        let mut content = Vec::new();
        if !words.is_empty() {
            content.push(json!({ "type": "text", "text": words }));
        }
        json!({ "type": "paragraph", "attrs": { "textAlign": align }, "content": content })
    };
    let (mut content, mut toned) = (Vec::new(), Vec::new());
    for piece in shorten(blocks) {
        let mut whole = |tone| toned.push(Toned { block: content.len(), words: None, tone });
        let block = match piece {
            Piece::Skipped(count) => {
                whole(Tone::Quiet);
                paragraph(&format!("{count} unchanged paragraphs"), json!("center"))
            }
            Piece::Block(Block::Same { block }) => {
                whole(Tone::Quiet);
                block.clone()
            }
            Piece::Block(Block::Added { block }) => {
                whole(Tone::Added);
                block.clone()
            }
            Piece::Block(Block::Removed { block }) => {
                whole(Tone::Removed);
                block.clone()
            }
            Piece::Block(Block::Edited { spans }) => {
                let mut words = String::new();
                for Part { op, text } in spans {
                    let from = words.len();
                    words.push_str(text);
                    let tone = match op {
                        Op::Same => continue,
                        Op::Add => Tone::Added,
                        Op::Del => Tone::Removed,
                    };
                    toned.push(Toned { block: content.len(), words: Some(from..words.len()), tone });
                }
                paragraph(&words, Value::Null)
            }
        };
        content.push(block);
    }
    Some((json!({ "type": "doc", "content": content }), toned))
}

fn look_width(session: &Session, w: &Window, width: f32) -> f32 {
    session.look(w).text_width(width)
}

pub fn view(w: &Window, id: Id<VersionPage>, pane: u64, width: f32, cx: &mut Cx<Window>) -> El {
    let t = &w.theme;
    let found = w.get(id).and_then(|page| Some((page, w.get(page.session)?)));
    let Some((page, session)) = found else { return el() };
    let kind = session.kind().unwrap_or_default();
    let is_text = kind == Kind::Text;
    let what = col()
        .grow(1.0)
        .shrink()
        .min_w(180.0)
        .child(text(reason(&page.version).to_owned()).font(ui(T2, STRONG)).color(t.ink).truncate())
        .child(text(date_time(page.version.at)).font(ui(T2, NORMAL)).color(t.ink_3));
    let choose = |key: &'static str, label: &str, whole: bool| {
        segment(t, label, page.whole == whole).key(key).on_press(move |w: &mut Window| {
            if let Some(page) = w.get_mut(id) {
                page.whole = whole;
            }
            set(w, id);
        })
    };
    let choice = is_text.then(|| {
        let all = [choose("show-changes", "Changes since then", false), choose("show-text", "Text as it was", true)];
        segments(t, "Show", all)
    });
    let back = icon_text_button(t, Solid, Some("clock-counter-clockwise"), "Bring this back").key("bring-back");
    let close = icon_button(t, On::Page, "x", "Back to the note", 18.0, false).key("close-version");
    let bar = row()
        .w_full()
        .flex_wrap()
        .px(16.0)
        .py(8.0)
        .gap(8.0)
        .items_center()
        .fill(t.panel)
        .child(what)
        .children(choice)
        .child(back.on_press(move |w: &mut Window| restore(w, id)))
        .child(close.on_press(|w: &mut Window, _: &mut Tx| workspace_mut(w).pane_mut().version = None));

    let key = format!("version-page-{pane}");
    let note = |words: &str| {
        el().px((width - look_width(session, w, width)) / 2.0).child(quiet(t, words).font(ui(T3, NORMAL)))
    };
    let content = match (&page.text, &page.doc) {
        (Some(text), _) => Some(text.view(w, &Around::of(cx, &key), width, &key)),
        (None, None) => None,
        (None, Some(_)) if is_text => Some(note("Nothing has changed since this version.")),
        (None, Some(_)) if kind == Kind::Map => Some(note("A relation map can be brought back, but not shown here.")),
        (None, Some(doc)) => {
            let gutter = (width - look_width(session, w, width)) / 2.0;
            Some(el().px(gutter).child(editors::preview(w, kind, doc, &session.title)))
        }
    };
    let content = col().w_full().pt(40.0).pb(cx.window_height() * 0.3).children(content);
    let page = scroller(&w.theme, key, content);
    let head = col().key("version-head").w_full().child(line(t)).child(bar).child(line(t));
    col().w_full().h_full().child(head).child(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(n: usize) -> Vec<Block> {
        (0..n).map(|n| Block::Same { block: json!(n) }).collect()
    }

    #[test]
    fn a_comparison_is_one_text() {
        let words = |text: &str| json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] });
        let part = |op: Op, text: &str| Part { op, text: text.into() };
        let blocks = [
            Block::Edited { spans: vec![part(Op::Same, "Đêm "), part(Op::Del, "mưa"), part(Op::Add, "tối")] },
            Block::Removed { block: words("Rain.") },
            Block::Same { block: words("Salt.") },
        ];
        let (doc, toned) = compare(&blocks).unwrap();
        assert_eq!(huangnotes_doc::text::plain(&doc), "Đêm mưatối\nRain.\nSalt.");
        // Places are counted in bytes.
        let tone = |block: usize, words: Option<(usize, usize)>, tone: Tone| Toned {
            block,
            words: words.map(|(a, b)| a..b),
            tone,
        };
        let from = "Đêm ".len();
        let both = "mưa".len();
        assert_eq!(
            toned,
            [
                tone(0, Some((from, from + both)), Tone::Removed),
                tone(0, Some((from + both, from + both + "tối".len())), Tone::Added),
                tone(1, None, Tone::Removed),
                tone(2, None, Tone::Quiet)
            ]
        );
        assert!(compare(&same(3)).is_none());
    }

    #[test]
    fn long_stretches_without_a_change_shrink() {
        let count = |blocks: &[Block]| {
            let shown = shorten(blocks);
            shown.iter().map(|piece| if let Piece::Skipped(n) = piece { *n } else { 0 }).collect::<Vec<_>>()
        };
        let change = || vec![Block::Added { block: Value::Null }];
        // At the beginning only the last one stays, in the middle one at both ends.
        assert_eq!(count(&[same(9), change(), same(9), change(), same(2)].concat()), [8, 0, 0, 0, 7, 0, 0, 0, 0]);
        assert_eq!(count(&[same(3), change(), same(3)].concat()), [0; 7]);
    }
}
