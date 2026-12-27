//! The line below a page: words, the status of a chapter, and what was written today.

use huangnotes_base::fonts::{NORMAL, T2, numeral, ui};
use huangnotes_base::time::today;
use huangnotes_base::types::{Kind, Status, WritingDay};
use huangnotes_base::ui::menu::At;
use huangnotes_base::ui::{R2, status_mark};
use huangnotes_base::words::{number, pages, plural};
use huangnotes_base::{Id, Window};
use rune::{El, Tx, el, row, text};
use serde_json::json;

use crate::editors::Editor;
use crate::rowmenu;
use crate::state::library::{library, one};
use crate::state::outline::outline;
use crate::state::read::{Fault, Reading, read};
use crate::state::session::{self, Session};
use crate::state::settings::settings;
use crate::state::workspace::workspace;
use crate::views::parts::pressable;

/// What was written today, on all devices.
#[derive(Default)]
pub struct Today(Reading<Vec<WritingDay>>);

pub fn follow(w: &mut Window) {
    if !workspace(w).pane().view.is_note() {
        return;
    }
    let (day, revision) = (today(), library(w).revision);
    let args = json!({ "from": day, "to": day });
    read(w, |w| Some(&mut w.the_mut::<Today>().0), (day, revision), Fault::Ignore, "writing.days", || args);
}

fn status(w: &Window, id: Id<Session>, now: Option<Status>, key: String) -> El {
    let t = &w.theme;
    let label = Status::label(now);
    let below = key.clone();
    pressable(label)
        .key(key)
        .h(24.0)
        .px(7.0)
        .mx(-7.0)
        .gap(6.0)
        .radius(R2)
        .hover_fill(t.well)
        .child(status_mark(now, 12.0, t.ink_2))
        .child(text(label).font(ui(T2, NORMAL)).color(t.ink_2).a11y_hidden())
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            let entries = rowmenu::statuses(now, move |w, status, _| session::set(w, id, one("status", json!(status))));
            w.open_menu(At::Below(below.clone()), entries, tx);
        })
}

pub fn view(w: &Window, id: Id<Session>, editor: Option<Editor>, width: f32) -> Option<El> {
    let t = &w.theme;
    let session = w.get(id)?;
    let goal = settings(w).daily_goal;
    let is_text = session.kind() == Some(Kind::Text);
    let chapter = session.chapter();
    // Counted for those who write a book or have set themselves a goal.
    let counts = chapter || goal > 0;
    if !is_text && !counts {
        return None;
    }
    let words = |words: String| text(words).font(numeral(T2, NORMAL)).color(t.ink_2);
    let quiet = |words: String| text(words).font(numeral(T2, NORMAL)).color(t.ink_3);
    let mut line = row().w_full().h(30.0).px(16.0).gap(18.0).items_center().clip_x();
    if is_text {
        let selected = editor.and_then(|editor| editor.count(w)).map_or(0, |count| count.selected);
        let of = if selected > 0 { format!("{} of ", number(selected)) } else { String::new() };
        let count = row().child(words(format!("{of}{}", plural(session.words, "word"))));
        let own = session.meta.number("goal").filter(|goal| *goal > 0.0);
        line = line.child(count.children(own.map(|goal| quiet(format!(" / {}", number(goal as u64))))));
        if chapter {
            line = line.child(status(w, id, session.meta.status(), format!("status-{}", id.number())));
        }
    }
    line = line.child(el().grow(1.0));
    if counts {
        let days = w.the::<Today>().0.value.as_deref().unwrap_or_default();
        let (added, removed) = days.iter().fold((0, 0), |sum, day| (sum.0 + day.added, sum.1 + day.removed));
        let tip = format!("{} words written, {} taken out", number(added), number(removed));
        let today = row().help(tip).child(words(format!("Today {}", number(added.saturating_sub(removed)))));
        line = line.child(today.children((goal > 0).then(|| quiet(format!(" / {}", number(goal))))));
    }
    let of_book = session.book().filter(|_| chapter && width > 520.0).and_then(|book| outline(w, book));
    if let Some(all) = of_book.map(|outline| outline.words()).filter(|all| *all > 0) {
        let printed = plural(pages(all.into()), "page");
        line = line.child(words(format!("Book {} words, {printed}", number(all))));
    }
    Some(line.key("status-line").role("contentinfo"))
}
