//! The buttons of the window, drawn like those of Windows 11: ten pixels wide, with a
//! line of one.

use huangnotes_base::Window;
use huangnotes_base::theme::Theme;
use rune::{Color, Cx, El, LineCap, Shape, Tx, canvas, el, row};

use crate::views::shell::{Frame, Pointer, frame};

pub const WIDTH: f32 = 46.0;

fn sign(path: &str, color: Color) -> El {
    canvas(Shape::new().stroke_svg(path, 1.0, LineCap::Butt, color)).size(10.0, 10.0).a11y_hidden()
}

fn button(t: &Theme, key: &'static str, label: &'static str, path: &str) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .w(WIDTH)
        .h_full()
        .center()
        .no_window_drag()
        .hover_fill(t.side_over)
        .press_fill(t.side_line)
        .child(sign(path, t.ink_2))
}

pub fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    let t = &w.theme;
    let maximized = cx.is_maximized();
    let (label, path) = if maximized {
        let path = "M2.5 2.5v-.5a1.5 1.5 0 0 1 1.5-1.5h4a1.5 1.5 0 0 1 1.5 1.5v4a1.5 1.5 0 0 1-1.5 1.5h-.5M1.5 2.5h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z";
        ("Restore the size", path)
    } else {
        ("Maximise", "M1.5.5h7a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1z")
    };
    let size = button(t, "maximise", label, path)
        .on_press(|_: &mut Window, tx: &mut Tx| tx.toggle_maximized())
        // The system offers its layouts there, if it knows where that is.
        .on_layout(|w: &mut Window, area: [f32; 4]| w.the::<Frame>().maximize.set(Some(area)));
    let size = match frame(w).pointer {
        Pointer::Out => size,
        Pointer::Over => size.fill(t.side_over),
        Pointer::Down => size.fill(t.side_line),
    };
    let close = button(t, "close", "Close", "M.5.5l9 9M9.5.5l-9 9")
        .hover_fill(t.leave)
        .press_fill(t.leave.mix(t.side, 0.15))
        .hover_group();
    let cross = sign("M.5.5l9 9M9.5.5l-9 9", t.leave_ink).group_opacity(0.0, 1.0);
    let close = close.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(cross));
    row()
        .key("window-buttons")
        .h_full()
        .child(button(t, "minimise", "Minimise", "M0 5.5h10").on_press(|_: &mut Window, tx: &mut Tx| tx.minimize()))
        .child(size)
        .child(close.on_press(crate::leave))
}
