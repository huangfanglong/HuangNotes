use std::rc::Rc;

use huangnotes_base::Window;
use huangnotes_base::types::Found;
use huangnotes_base::ui::choices::{Act, Choice, Choices};
use rune::{El, TextEdit, Tx};
use serde_json::json;

use super::{close, pick_part};
use crate::icons::found_icon;
use crate::rowmenu;
use crate::state::library::ROOT;
use crate::state::read::{Fault, Reading, read};
use crate::views::parts::way;

type Done = Rc<dyn Fn(&mut Window, String, &mut Tx)>;

pub struct Pick {
    title: String,
    action: String,
    /// Notes that make no sense here, such as the one that is moved.
    without: Vec<String>,
    done: Done,
    query: TextEdit,
    at: usize,
    of: String,
    notes: Reading<Vec<Found>>,
    /// Enter was pressed for these words, maybe before their list was there.
    entered: Option<String>,
}

impl Pick {
    pub fn new(
        title: &str,
        action: &str,
        without: Vec<String>,
        done: impl Fn(&mut Window, String, &mut Tx) + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            action: action.into(),
            without,
            done: Rc::new(done),
            query: TextEdit::new(""),
            at: 0,
            of: String::new(),
            notes: Reading::default(),
            entered: None,
        }
    }

    fn choices(&self) -> Vec<Choice> {
        let without = |id: &String| self.without.contains(id);
        let fits = |note: &&Found| !without(&note.id) && !note.path.iter().any(|crumb| without(&crumb.id));
        let notes = self.notes.value.iter().flatten().filter(fits).map(|note| Choice {
            key: note.id.clone(),
            icon: found_icon(note),
            label: rowmenu::name(&note.title, false).into(),
            detail: way(&note.path),
        });
        // Relations need a note; only moving and placing can use the top level.
        let top = self.action != "Choose" && "top level".contains(&self.query.text.to_lowercase());
        let top = top.then(|| Choice {
            key: ROOT.into(),
            icon: "books".into(),
            label: "Top level".into(),
            detail: String::new(),
        });
        notes.chain(top).collect()
    }

    pub fn view(&self, w: &Window) -> El {
        let list = self.choices();
        let choices = Choices {
            key: "pick",
            label: &format!("{}. {}", self.title, self.action),
            placeholder: &format!("{} …", self.title),
            query: &self.query,
            at: self.at,
            list: &list,
        };
        choices.build(&w.theme, |w| Some(&mut pick_part(w)?.query), act)
    }
}

fn act(w: &mut Window, act: Act, tx: &mut Tx) {
    let Some(pick) = pick_part(w) else { return };
    match act {
        Act::Go(at) => pick.at = at,
        Act::Enter(_) => {
            pick.entered = Some(pick.query.text.clone());
            enter(w, tx);
        }
        Act::Close => close(w, tx),
        Act::Choose(at, _) => {
            let (chosen, done) = (pick.choices().into_iter().nth(at), pick.done.clone());
            if let Some(choice) = chosen {
                close(w, tx);
                done(w, choice.key, tx);
            }
        }
    }
}

/// Does what Enter asked for, once the list belongs to the words.
fn enter(w: &mut Window, tx: &mut Tx) -> bool {
    let Some(pick) = pick_part(w).filter(|pick| pick.of == pick.query.text && pick.notes.is_current()) else {
        return false;
    };
    let at = pick.at;
    if pick.entered.take().is_none_or(|words| words != pick.of) {
        return false;
    }
    act(w, Act::Choose(at, false), tx);
    true
}

pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    let Some(pick) = pick_part(w) else { return false };
    let query = pick.query.text.clone();
    if pick.of != query {
        (pick.of, pick.at) = (query.clone(), 0);
    }
    let args = json!({ "query": query, "limit": 20 });
    read(w, |w| Some(&mut pick_part(w)?.notes), query, Fault::Ignore, "search.titles", || args);
    enter(w, tx)
}
