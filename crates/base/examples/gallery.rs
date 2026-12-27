//! All small controls on one page: `cargo run -p huangnotes-base --example gallery -- --scene dark --snap controls.png`
use huangnotes_base::fonts::{self, NORMAL, T3, T5};
use huangnotes_base::theme::{Accent, Cloth, Theme};
use huangnotes_base::types::Status;
use huangnotes_base::ui::{
    self, Danger, On, Plain, Solid,
    menu::{At, Item},
};
use huangnotes_base::{Window, icons, testing};
use rune::{Cx, El, TextEdit, col, el, row, text};

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    cx.help_look(ui::help_look(&w.theme));
    let t = &w.theme;
    let edit = &w.the::<Vec<TextEdit>>()[0];
    let buttons = row()
        .gap(8.0)
        .items_center()
        .child(ui::button(t, Solid, "Save").key("save").on_press(|w: &mut Window| w.toast("Saved.")))
        .child(ui::icon_text_button(t, Plain, Some("note-pencil"), "New note").key("new"))
        .child(ui::button(t, Danger, "Delete").key("delete"))
        .child(ui::off(ui::button(t, Plain, "Not now").key("off"), true))
        .child(ui::with_keys(
            ui::icon_button(t, On::Page, "gear-six", "Settings", 18.0, false).key("gear"),
            Some("Mod+,"),
        ))
        .child(ui::icon_button(t, On::Page, "highlighter", "Mark", 18.0, true).key("mark"));
    let faces = ["literata", "source", "garamond", "vollkorn", "gentium"].map(|key| {
        let face = huangnotes_base::face::Face::read(&key.into()).unwrap();
        let style = rune::tok::TextStyle {
            family: fonts::family(&face),
            line_height: 30.0,
            ..rune::tok::TextStyle::new(19.0 * face.scale(), 400.0)
        };
        text("The ferry left. Đêm ấy trời đổ mưa. 雨下了一夜。").font(style).color(t.ink)
    });
    let swatches = row().gap(4.0).children(Accent::ALL.map(|(a, name)| {
        let own = Theme::new(t.dark, a);
        ui::swatch(t, name, own.solid, own.solid_ink, true, a == t.accent_name).key(name)
    }));
    let cloths = row().gap(4.0).children(Cloth::ALL.map(|(c, key, name)| {
        let (g, i) = c.cover();
        ui::swatch(t, name, g, i, false, c == Cloth::Clay).key(key)
    }));
    let marks = row().gap(10.0).items_center().children(
        [None, Some(Status::Idea), Some(Status::Draft), Some(Status::Revised), Some(Status::Final)]
            .map(|s| ui::status_mark(s, 16.0, t.ink_2)),
    );
    let icons = row()
        .flex_wrap()
        .gap(8.0)
        .children(icons::NOTE_ICONS[..24].iter().map(|name| icons::glyph(name, 20.0, t.ink_2)));
    let left = col()
        .w(420.0)
        .gap(16.0)
        .child(ui::heading(t, "Controls", T5))
        .child(buttons)
        .child(ui::labelled(
            t,
            "Title",
            ui::field(t, edit, "Untitled").key("title").on_edit(|w: &mut Window| &mut w.the_mut::<Vec<TextEdit>>()[0]),
            Some("Shown in the tree."),
            None,
        ))
        .child(ui::labelled(
            t,
            "Password",
            ui::field(t, edit, "").key("secret").secure(),
            None,
            Some("That isn't the password."),
        ))
        .child(ui::toggle(t, true, "Spelling", Some("Underlines words that the system doesn't know.")).key("spelling"))
        .child(ui::toggle(t, false, "Typewriter scrolling", None).key("typewriter"))
        .child(
            ui::segments(
                t,
                "Theme",
                [
                    ui::segment(t, "System", false).key("system"),
                    ui::segment(t, "Light", !t.dark).key("light"),
                    ui::segment(t, "Dark", t.dark).key("dark"),
                ],
            )
            .self_start(),
        )
        .child(swatches)
        .child(cloths)
        .child(marks)
        .child(icons);
    let right =
        col().grow(1.0).gap(6.0).child(text("Typefaces").font(fonts::ui(T3, NORMAL)).color(t.ink_3)).children(faces);
    let body = row().w_full().h_full().padding(28.0).gap(40.0).fill(t.page).child(left).child(right);
    el().w_full().h_full().child(body).children(ui::overlays(w))
}

fn begin(w: &mut Window) {
    w.set(vec![TextEdit::new("Mưa đêm")]);
    fonts::register();
    ["Archivo SemiBold", "Literata", "Source Serif 4", "EB Garamond", "Vollkorn", "Gentium Book Plus"]
        .iter()
        .for_each(|f| fonts::load(f));
}

fn main() {
    let mut spec = testing::spec(page, (1000.0, 760.0));
    spec.scenes = &[
        ("light", begin),
        ("dark", |w| {
            begin(w);
            w.theme = Theme::new(true, Accent::Pine);
        }),
        ("menu", |w| {
            begin(w);
            let sub =
                vec![Item::new("Note").icon("note-pencil").into(), Item::new("Sketch").icon("scribble-loop").into()];
            w.open_menu(
                At::Point(460.0, 200.0),
                vec![
                    huangnotes_base::ui::menu::Entry::Heading("New in “Research”".into()),
                    Item::new("New inside").icon("plus").items(sub).into(),
                    Item::new("Rename").icon("pencil-simple").shortcut(Some("F2")).into(),
                    huangnotes_base::ui::menu::Entry::Line,
                    Item::new("First draft").checked(true).into(),
                    Item::new("Export").icon("export").off(true).into(),
                    Item::new("Move to trash").icon("trash").danger().shortcut(Some("Delete")).into(),
                ],
                &mut rune::Tx::default(),
            );
        }),
        ("dialog", |w| {
            begin(w);
            w.question = Some(
                huangnotes_base::ui::ask::Question::new("Delete this version?", "Delete")
                    .text("It can't be brought back. The text as it is now stays.")
                    .danger(),
            );
            w.toast("Kept a version.");
            w.offer("“Chapter two” is in the trash.", "Undo", |_, _| {});
        }),
    ];
    spec.init = || {
        let mut w = Window::new(page);
        begin(&mut w);
        w
    };
    rune::App::new(spec).run();
}
