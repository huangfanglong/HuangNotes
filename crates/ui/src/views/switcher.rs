//! One field to go to any note and to run any command.

use huangnotes_base::types::{Found, Kind};
use huangnotes_base::ui::choices::{Act, Choice, Choices};
use huangnotes_base::ui::keys;
use huangnotes_base::{Window, attempt, with};
use rune::{El, TextEdit, Tx};
use serde_json::json;

use crate::commands::{self, Command};
use crate::icons::found_icon;
use crate::rowmenu;
use crate::state::library::{NewNote, ROOT, library};
use crate::state::read::{Fault, Reading, read};
use crate::state::workspace::{Open, Where, open as open_note, workspace};
use crate::views::parts::way;

/// The switcher while it is open.
struct Asked {
    query: TextEdit,
    at: usize,
    /// The words when the place in the list was chosen.
    of: String,
    notes: Reading<Vec<Found>>,
    /// Enter was pressed for these words, and whether for a new tab. Who types fast does
    /// that before their list is there.
    entered: Option<(String, bool)>,
}

#[derive(Default)]
pub struct Switcher(Option<Asked>);

enum Does {
    Open(String),
    Run(&'static Command),
    New(String),
}

pub fn open(w: &mut Window) {
    let asked = Asked { query: TextEdit::new(""), at: 0, of: String::new(), notes: Reading::default(), entered: None };
    w.the_mut::<Switcher>().0 = Some(asked);
}

pub fn is_open(w: &Window) -> bool {
    w.the::<Switcher>().0.is_some()
}

fn asked(w: &mut Window) -> Option<&mut Asked> {
    w.the_mut::<Switcher>().0.as_mut()
}

pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    let revision = library(w).revision;
    let Some(asked) = asked(w) else { return false };
    let query = asked.query.text.clone();
    if asked.of != query {
        (asked.of, asked.at) = (query.clone(), 0);
    }
    let args = json!({ "query": query, "limit": 12 });
    read(w, |w| Some(&mut self::asked(w)?.notes), (revision, query), Fault::Ignore, "search.titles", || args);
    enter(w, tx)
}

/// Does what Enter asked for, once the list belongs to the words.
fn enter(w: &mut Window, tx: &mut Tx) -> bool {
    let Some(asked) = asked(w).filter(|asked| asked.of == asked.query.text && asked.notes.is_current()) else {
        return false;
    };
    let at = asked.at;
    let Some((_, tab)) = asked.entered.take().filter(|(words, _)| *words == asked.of) else { return false };
    act(w, Act::Choose(at, tab), tx);
    true
}

/// The commands that fit. What one is called counts for more than its hidden keywords.
fn fitting(query: &str, possible: impl Fn(&Command) -> bool) -> Vec<&'static Command> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let fits = |text: &str| words.iter().all(|word| text.to_lowercase().contains(word));
    let possible: Vec<&'static Command> = commands::ALL.iter().copied().filter(|command| possible(command)).collect();
    let (named, others): (Vec<_>, Vec<_>) = possible.into_iter().partition(|command| fits(command.label));
    let related = others.into_iter().filter(|command| fits(&format!("{} {}", command.label, command.words)));
    named.into_iter().chain(related).take(6).collect()
}

fn choices(w: &Window, asked: &Asked) -> Vec<(Choice, Does)> {
    let query = &asked.query.text;
    let title = query.trim();
    let here = workspace(w).note();
    let notes = asked.notes.value.iter().flatten();
    let notes = notes.filter(|note| !query.is_empty() || Some(&note.id[..]) != here).map(|note| {
        let choice = Choice {
            key: note.id.clone(),
            icon: found_icon(note),
            label: rowmenu::name(&note.title, false).into(),
            detail: way(&note.path),
        };
        (choice, Does::Open(note.id.clone()))
    });
    let commands = fitting(query, |command| (command.when)(w)).into_iter().map(|command| {
        let choice = Choice {
            key: command.label.replace(' ', "-"),
            icon: command.icon.into(),
            label: command.label.into(),
            detail: command.shortcut.map(keys::write).unwrap_or_default(),
        };
        (choice, Does::Run(command))
    });
    let new = (!title.is_empty()).then(|| {
        let choice = Choice {
            key: "new".into(),
            icon: "plus".into(),
            label: format!("New note “{title}”"),
            detail: "At the top level".into(),
        };
        (choice, Does::New(title.to_owned()))
    });
    notes.chain(commands).chain(new).collect()
}

fn act(w: &mut Window, act: Act, tx: &mut Tx) {
    match act {
        Act::Go(at) => {
            if let Some(asked) = asked(w) {
                asked.at = at;
            }
        }
        Act::Enter(tab) => {
            if let Some(asked) = asked(w) {
                asked.entered = Some((asked.query.text.clone(), tab));
                enter(w, tx);
            }
        }
        Act::Close => w.the_mut::<Switcher>().0 = None,
        Act::Choose(at, tab) => {
            let Some(asked) = w.the_mut::<Switcher>().0.take() else { return };
            let Some((_, does)) = choices(w, &asked).into_iter().nth(at) else { return };
            match does {
                Does::Open(id) => open_note(w, &id, Open::at(if tab { Where::Tab } else { Where::Here })),
                Does::Run(command) => (command.run)(w, tx),
                Does::New(title) => attempt(async move {
                    let id = NewNote::new(ROOT, Kind::Text, title).create().await?;
                    with(move |w, _| open_note(w, &id, Open::default())).await;
                    Ok(())
                }),
            }
        }
    }
}

pub fn view(w: &Window) -> Option<El> {
    let asked = w.the::<Switcher>().0.as_ref()?;
    let list: Vec<Choice> = choices(w, asked).into_iter().map(|(choice, _)| choice).collect();
    let choices = Choices {
        key: "switcher",
        label: "Go to a note or run a command",
        placeholder: "Title of a note, or what you want to do",
        query: &asked.query,
        at: asked.at,
        list: &list,
    };
    Some(choices.build(&w.theme, |w| Some(&mut self::asked(w)?.query), act))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_found_by_its_name_first() {
        let names = |query: &str| fitting(query, |_| true).iter().map(|command| command.label).collect::<Vec<_>>();
        assert!(names("").is_empty());
        assert_eq!(names("trash")[0], "Trash");
        // By a word that isn't in its name.
        assert_eq!(names("night"), ["Dark mode"]);
    }
}
