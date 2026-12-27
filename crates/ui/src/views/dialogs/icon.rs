use std::rc::Rc;

use huangnotes_base::Window;
use huangnotes_base::icons::{NOTE_ICONS, glyph};
use huangnotes_base::ui::dialog::Dialog;
use huangnotes_base::ui::{Plain, R2, button};
use rune::{Color, El, Tx, col, el, row};

use super::close;

type Done = Rc<dyn Fn(&mut Window, Option<String>, &mut Tx)>;

pub struct Icons {
    now: Option<String>,
    done: Done,
}

impl Icons {
    pub fn new(now: Option<String>, done: impl Fn(&mut Window, Option<String>, &mut Tx) + 'static) -> Self {
        Self { now, done: Rc::new(done) }
    }

    pub fn view(&self, w: &Window) -> El {
        const WIDE: f32 = 37.8;
        let t = &w.theme;
        let choose = |icon: Option<String>| {
            let done = self.done.clone();
            move |w: &mut Window, tx: &mut Tx| {
                close(w, tx);
                done(w, icon.clone(), tx);
            }
        };
        let one = |name: &&str| {
            let on = self.now.as_deref() == Some(*name);
            let base = el()
                .key(format!("icon-{name}"))
                .role("button")
                .label(name.replace('-', " "))
                .focusable(true)
                .press_on_return()
                .size(WIDE, WIDE)
                .center()
                .radius(R2)
                .fill(if on { t.tint } else { Color::TRANSPARENT })
                .child(glyph(name, 21.0, if on { t.accent } else { t.ink_2 }));
            let base = if on { base.outline(1.5, 0.0, t.accent) } else { base.hover_fill(t.tint) };
            base.on_press(choose(Some((*name).to_owned())))
        };
        let lines = NOTE_ICONS.chunks(10).map(|chunk| row().gap(2.0).children(chunk.iter().map(one)));
        let none = button(t, Plain, "No icon").key("icon-none").on_press(choose(None));
        Dialog::new("icons", "Icon").width(440.0).build(t, col().w_full().gap(2.0).children(lines), vec![none], close)
    }
}
