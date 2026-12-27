//! The comments that somebody has left in a text.

use huangnotes_base::Window;
use huangnotes_base::fonts::{NORMAL, T1, T3, family, ui};
use huangnotes_base::time::{ago, now};
use huangnotes_base::ui::{R2, keys, quiet};
use rune::tok::TextStyle;
use rune::{El, Tx, col, text};

use crate::state::settings::settings;
use crate::state::workspace::workspace;
use crate::views::parts::pressable;

pub fn view(w: &Window) -> El {
    let t = &w.theme;
    let Some(editor) = workspace(w).pane().page.as_ref().and_then(|page| page.editor()) else { return col() };
    let all = editor.comments(w);
    if all.is_empty() {
        let words = format!(
            "Select some text and press {} to leave yourself a comment. Comments are never printed or exported.",
            keys::write("Mod+Alt+M")
        );
        return quiet(t, &words).font(ui(T3, NORMAL));
    }
    let face = settings(w).face.clone();
    let quoted = TextStyle { family: family(&face), line_height: T3 * 1.45, ..TextStyle::new(T3, NORMAL) };
    let lines = all.into_iter().map(|comment| {
        let label = if comment.text.is_empty() { &comment.quote } else { &comment.text };
        let when = comment.at.map(|at| text(ago(at, now())).font(ui(T1, NORMAL)).color(t.ink_3));
        let words = col()
            .w_full()
            .gap(3.0)
            .child(text(comment.quote.clone()).font(quoted).color(t.ink_2).wrap().max_lines(2))
            .child(text(comment.text.clone()).font(ui(T3, NORMAL)).color(t.ink).wrap())
            .children(when);
        pressable(label.clone())
            .key(format!("comment-{}", comment.id))
            .mx(-10.0)
            .padding(10.0)
            .radius(R2)
            .hover_fill(t.well)
            .child(words)
            .on_press(move |w: &mut Window, tx: &mut Tx| editor.go_to_comment(w, &comment, tx))
    });
    col().w_full().gap(2.0).children(lines)
}
