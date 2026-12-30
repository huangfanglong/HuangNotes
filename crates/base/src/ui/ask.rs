//! Questions that need an answer before work goes on.

use futures::channel::oneshot;
use rune::{El, TextEdit, Tx, col};

use crate::theme::Theme;
use crate::ui::dialog::Dialog;
use crate::ui::{Danger, Plain, Solid, button, field, labelled, words};
use crate::{Window, with};

#[derive(Default)]
pub struct Question {
    pub title: String,
    pub text: Option<String>,
    pub action: String,
    pub danger: bool,
    /// The return key says no.
    careful: bool,
    /// Asks for a line of text, starting from this.
    pub value: Option<TextEdit>,
    pub label: Option<String>,
    /// Shows dots instead of the text.
    pub secret: bool,
    reply: Option<oneshot::Sender<Option<String>>>,
}

impl Question {
    pub fn new(title: impl Into<String>, action: impl Into<String>) -> Self {
        Self { title: title.into(), action: action.into(), ..Self::default() }
    }
    pub fn text(self, text: impl Into<String>) -> Self {
        Self { text: Some(text.into()), ..self }
    }
    pub fn danger(self) -> Self {
        Self { danger: true, ..self }
    }
    /// For a question that nobody expects, because it comes when they wanted something else. The
    /// return key does no harm then.
    pub fn careful(self) -> Self {
        Self { careful: true, ..self }
    }
    pub fn label(self, label: impl Into<String>) -> Self {
        Self { label: Some(label.into()), ..self }
    }
    pub fn secret(self) -> Self {
        Self { secret: true, ..self }
    }

    async fn ask(mut self) -> Option<String> {
        let (reply, answer) = oneshot::channel();
        self.reply = Some(reply);
        with(|w, _| w.question = Some(self)).await;
        answer.await.ok().flatten()
    }

    /// Yes or no.
    pub async fn confirm(self) -> bool {
        self.ask().await.is_some()
    }

    /// A line of text, unless somebody thinks better of it.
    pub async fn line(mut self, value: &str) -> Option<String> {
        let mut edit = TextEdit::new(value);
        edit.set_selection(0, value.len());
        self.value = Some(edit);
        self.ask().await
    }
}

fn answer(w: &mut Window, yes: bool) {
    let Some(mut question) = w.question.take() else { return };
    let text = question.value.as_ref().map(|edit| edit.text.clone()).unwrap_or_default();
    if let Some(reply) = question.reply.take() {
        let _ = reply.send(yes.then_some(text));
    }
}

pub(super) fn view(t: &Theme, w: &Window) -> Option<El> {
    let q = w.question.as_ref()?;
    let mut body = col().w_full().gap(14.0);
    if let Some(text) = &q.text {
        body = body.child(words(t, text).color(t.ink_2));
    }
    if let Some(edit) = &q.value {
        let mut line = field(t, edit, "")
            .key("question-line")
            .label(q.label.clone().unwrap_or_else(|| q.title.clone()))
            .autofocus();
        line = line.on_edit_opt(|w: &mut Window| w.question.as_mut()?.value.as_mut());
        line = line.on_submit(|w: &mut Window, _: &mut Tx| answer(w, true));
        if q.secret {
            line = line.secure();
        }
        body = body.child(match &q.label {
            Some(label) => labelled(t, label, line, None, None),
            None => line,
        });
    }
    let mut yes = button(t, if q.danger { Danger } else { Solid }, &q.action).key("question-yes");
    let mut no = button(t, Plain, "Cancel").key("question-no");
    if q.careful {
        no = no.default_button();
    } else {
        yes = yes.default_button();
    }
    let yes = yes.on_press(|w: &mut Window| answer(w, true));
    let no = no.on_press(|w: &mut Window| answer(w, false));
    Some(Dialog::new("question", q.title.clone()).width(420.0).build(t, body, vec![no, yes], |w, _| answer(w, false)))
}
