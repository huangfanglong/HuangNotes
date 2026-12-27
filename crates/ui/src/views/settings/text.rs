use huangnotes_base::theme::Theme;
use huangnotes_base::ui::labelled;
use huangnotes_base::{Id, Window};
use rune::{El, TextEdit, Tx};

use super::{prose, rows, title};
use crate::state::settings::{Indent, Quotes, Settings, change, settings};
use crate::views::details::whole;
use crate::views::lines::{self, Lines};
use crate::views::look_fields::{self, Fields, Target};
use crate::views::parts::{field, select, toggle};
use crate::views::prose::sample;
use crate::views::shell::page_width;

const INDENTS: [(Indent, &str); 3] = [
    (Indent::Books, "Space between them, indented in books"),
    (Indent::Nowhere, "Space between them everywhere"),
    (Indent::Everywhere, "First line indented everywhere"),
];
const QUOTES: [(Quotes, &str); 5] = [
    (Quotes::Curly, "“English” and ‘inside’"),
    (Quotes::German, "„German“ and ‚inside‘"),
    (Quotes::French, "« French » and ‹ inside ›"),
    (Quotes::Cjk, "「Corner」 and 『inside』"),
    (Quotes::Straight, "\"As typed\""),
];

pub fn follow(w: &mut Window, lines: Id<Lines>) {
    let goal = settings(w).daily_goal;
    if let Some(lines) = w.get_mut(lines) {
        lines.show("daily-goal", &if goal > 0 { goal.to_string() } else { String::new() });
    }
}

fn goal(t: &Theme, edit: &TextEdit, placeholder: &str) -> El {
    field(t, edit, placeholder).label("Words a day")
}

pub fn view(w: &Window, lines: Id<Lines>, width: f32) -> El {
    let t = &w.theme;
    let all = settings(w);
    let named =
        |all: &[(Indent, &str)]| all.iter().map(|(value, name)| (*value, (*name).to_owned())).collect::<Vec<_>>();
    let paragraphs = select(t, "indent", "Paragraphs", named(&INDENTS), &all.indent, |w, value, _| {
        change(w, |all| all.indent = value);
    });
    let fields = Fields {
        target: Target::Defaults,
        page: page_width(w),
        width,
        drawing: true,
        paragraphs: Some(labelled(t, "Paragraphs", paragraphs, None, None)),
    };
    let quotes = QUOTES.map(|(value, name)| (value, name.to_owned()));
    let quotes = select(t, "quotes", "Quotation marks", quotes, &all.quotes, |w, value, _| {
        change(w, |all| all.quotes = value);
    });
    let switch = |key: &'static str, label: &str, help: Option<&str>, of: fn(&mut Settings) -> &mut bool| {
        let on = *of(&mut all.clone());
        toggle(t, on, label, help).key(key).on_press(move |w: &mut Window| change(w, |all| *of(all) = !on))
    };
    let keep = |w: &mut Window, words: String, _: &mut Tx| {
        let goal = whole(&words).min(u32::MAX.into()) as u32;
        change(w, |all| all.daily_goal = goal);
    };
    let day = lines::line(w, lines, "daily-goal", goal, "", keep);
    let about = "The typeface goes along to your other devices. Size, spacing and page width stay with this one, because \
                 screens differ. A single note or a book can be set differently with the button Aa above it.";
    let typewriter = "The page moves, the line you write stays at one height. Always on in focus mode.";
    let spelling = "With the dictionaries of your system. Text in a language it has none for isn't marked.";
    let day_help = "Shown next to today's count. Leave it empty for no goal.";
    rows()
        .child(sample(w, &Target::Defaults.look(w), false))
        .child(look_fields::view(w, fields))
        .child(prose(w, about))
        .child(title(w, "While typing"))
        .child(labelled(t, "Quotation marks", quotes, None, None))
        .child(switch("dashes", "Turn -- into — and ... into …", None, |all| &mut all.dashes))
        .child(switch("spelling", "Check spelling", Some(spelling), |all| &mut all.spelling))
        .child(switch("dim", "Dim everything but this paragraph", None, |all| &mut all.dim))
        .child(switch("typewriter", "Typewriter scrolling", Some(typewriter), |all| &mut all.typewriter))
        .child(labelled(t, "Words a day", day, Some(day_help), None))
}
