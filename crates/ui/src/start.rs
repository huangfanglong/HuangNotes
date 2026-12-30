//! From an empty window to an open library, and back.

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use futures::channel::oneshot;
use futures::future::select;
use huangnotes_base::fonts::{self, T6};
use huangnotes_base::pictures;
use huangnotes_base::tasks::{ms, sleep, spawn};
use huangnotes_base::types::Event;
use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::{Plain, STRIP, button, heading, overlays, words};
use huangnotes_base::words::{number, plural};
use huangnotes_base::{Window, api, attempt, with};
use rune::{Cx, El, KeyEvent, PointerButton, PointerEvent, Tx, col, el, row};
use serde_json::json;

use crate::embeds::{self, Embeds};
use crate::follow::{self, Told, touch};
use crate::reader::Reader;
use crate::state::library::{self, Library};
use crate::state::outline::Outlines;
use crate::state::session::{self, Lost, Sessions};
use crate::state::settings::{self, AsideTab, Choices, settings as all};
use crate::state::workspace::{self, Open, Workspace, open, workspace_mut};
use crate::views::aside::Aside;
use crate::views::dialogs::Dialogs;
use crate::views::face_field::Faces;
use crate::views::look_fields::Trying;
use crate::views::shell::{Frame, Spot};
use crate::views::sidebar::Search;
use crate::views::status::Today;
use crate::views::switcher::Switcher;
use crate::views::tabs::Strip;
use crate::views::text_panel::Panels;
use crate::views::tree::Tree;
use crate::views::{pane, shell, window_buttons};
use crate::{commands, editors, looks};

/// What the core tells without being asked.
pub type Events = UnboundedReceiver<Event>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Starting,
    Ready,
    /// The library couldn't be opened, and why.
    Failed(String),
    /// The window closes as soon as everything is stored.
    Leaving,
}

pub fn stage(w: &Window) -> &Stage {
    w.the::<Stage>()
}

/// What the window has to know from the program around it.
pub struct Start {
    pub size: (f32, f32),
    /// Buttons for the window are drawn in the strip. A Mac has its own.
    pub buttons: bool,
    /// Gets to know where the button for the full size is.
    pub maximize: Spot,
    /// Dark or light, as far as the settings say so. Nothing is for what the system has.
    pub dark: Option<bool>,
    /// Hears whether the window is dark now, for what the system draws around it.
    pub themed: Option<Themed>,
    pub events: Events,
}

pub type Themed = Box<dyn Fn(bool)>;

/// Puts everything into the window and opens the library.
pub fn start(w: &mut Window, start: Start) {
    w.set(Stage::Starting);
    w.set(Frame::new(start.size, start.buttons, start.maximize));
    w.set(looks::System::new(start.dark, start.themed));
    w.set(Choices::default());
    w.set(Library::default());
    w.set(Workspace::default());
    w.set(Sessions::default());
    w.set(Outlines::default());
    w.set(Reader::default());
    w.set(Told::default());
    w.set(Tree::default());
    w.set(Search::default());
    w.set(Strip::default());
    w.set(Aside::default());
    w.set(Today::default());
    w.set(Switcher::default());
    w.set(Dialogs::default());
    w.set(Panels::default());
    w.set(Faces::default());
    w.set(Trying::default());
    w.set(Embeds::default());
    w.set(embeds::host());
    w.set(editors::boards());
    w.follow = Some(follow::follow);
    w.keys = Some(shell::on_key);
    spawn(async move {
        begin().await;
        take(start.events).await;
    });
}

async fn begin() {
    let opened = async {
        settings::load().await?;
        library::start().await
    };
    let opened = opened.await;
    let tabs = with(|w, _| (all(w).tabs.clone(), all(w).tab)).await;
    if opened.is_ok() {
        workspace::restore(tabs.0, tabs.1).await;
    }
    with(move |w, _| {
        w.set(match opened {
            Ok(()) => Stage::Ready,
            Err(error) => Stage::Failed(error.message),
        });
    })
    .await;
}

/// Takes in what the core tells, one after another.
async fn take(mut events: Events) {
    while let Some(event) = events.next().await {
        match event {
            Event::Changes(changes) => attempt(async move {
                if changes.synced {
                    // What was missing may have come.
                    fonts::retry();
                    huangnotes_sketch::retry();
                    with(|w, _| pictures::retry(w)).await;
                }
                if changes.everything || changes.settings.iter().any(|name| name == "typeface") {
                    settings::follow_face().await?;
                }
                let (changed, everything) = (changes.settings.clone(), changes.everything);
                with(move |w, _| huangnotes_sketch::follow_shapes(w, &changed, everything)).await;
                library::apply(changes).await
            }),
            Event::Sync { remotes } => with(move |w, _| w.the_mut::<Library>().remotes = remotes).await,
            Event::Protection { status } => with(move |w, _| w.the_mut::<Library>().protection = status).await,
            Event::Import { notes } => with(move |w, _| w.the_mut::<Library>().importing = notes).await,
            Event::Merged { conflicts, recovered, rescued } => {
                with(move |w, _| merged(w, &conflicts, &recovered, &rescued)).await;
            }
        }
    }
}

/// Says what became of notes that two devices changed at the same time.
fn merged(w: &mut Window, conflicts: &[String], recovered: &[String], rescued: &[String]) {
    let shows = |id: &String| {
        let id = id.clone();
        move |w: &mut Window, _: &mut Tx| open(w, &id, Open::default())
    };
    if let Some(first) = conflicts.first() {
        let show = shows(first);
        w.offer("Two devices changed the same words. Both versions are in the history.", "Look at it", move |w, tx| {
            show(w, tx);
            commands::show_aside(w, AsideTab::History);
        });
    }
    if let Some(first) = recovered.first() {
        w.offer("A note lost its place on another device. It is at the top level now.", "Show it", shows(first));
    }
    if let Some(first) = rescued.first() {
        let text = match rescued.len() {
            1 => "Another device deleted a note for good that you still use here. It is kept as a new note.".to_owned(),
            count => format!(
                "Another device deleted {} notes for good that you still use here. They are kept as new notes.",
                number(count as u64)
            ),
        };
        w.offer(text, "Show it", shows(first));
    }
}

/// Saves what is unsaved and lets the program end. If something can't be saved, and can't be put
/// aside either, it asks before that is lost.
pub fn leave(w: &mut Window, _: &mut Tx) {
    if std::mem::replace(w.the_mut::<Stage>(), Stage::Leaving) == Stage::Leaving {
        return;
    }
    // When Windows shuts down, it doesn't wait for an answer.
    let asks = !rune::session_ending();
    // On its own, so that nothing breaks off when the wait for it is over. The window may stay.
    let (done, saved) = oneshot::channel();
    spawn(async move {
        session::flush_all().await;
        let _ = settings::flush().await;
        let _ = done.send(());
    });
    spawn(async move {
        // The library may not answer at all.
        select(saved, Box::pin(sleep(ms(5000)))).await;
        if asks && let Some((note, question)) = with(|w, _| unsaved(w)).await {
            with(|w, _| w.set(Stage::Ready)).await;
            if !question.confirm().await {
                // Its page says what can be done, also if it was closed before.
                with(move |w, _| workspace_mut(w).bring(&note)).await;
                return;
            }
        }
        let _ = api::tell("app.close", json!({})).await;
    });
}

/// Asks whether writing may be lost that is nowhere but in this window. Comes with the note it
/// is about, or the first of them.
fn unsaved(w: &Window) -> Option<(String, Question)> {
    let lost = session::only_here(w);
    let several = lost.len() as u64;
    let Lost { id, name, why } = lost.into_iter().next()?;
    let title =
        if several == 1 { format!("{name} isn't saved") } else { format!("{} aren't saved", plural(several, "note")) };
    let text = format!("{why} What you wrote last is lost if you close the window now.");
    Some((id, Question::new(title, "Close anyway").text(text).danger().careful()))
}

fn failed(w: &Window, why: &str) -> El {
    let t = &w.theme;
    let again = button(t, Plain, "Try again").key("start-again").on_press(|w: &mut Window| {
        w.set(Stage::Starting);
        spawn(begin());
    });
    let content = col()
        .w_full()
        .max_w(520.0)
        .padding(24.0)
        .gap(14.0)
        .items_start()
        .child(heading(t, "The library couldn't be opened", T6))
        .child(words(t, why).color(t.ink_2))
        .child(again);
    el().w_full().h_full().center().child(content)
}

/// Draws the whole window.
pub fn root(w: &Window, cx: &mut Cx<Window>) -> El {
    looks::see(w, cx);
    cx.help_look(huangnotes_base::ui::help_look(&w.theme));
    let ready = matches!(stage(w), Stage::Ready | Stage::Leaving);
    // What shows first has the colours that everything will have in a moment.
    let ground = if ready { w.theme.side } else { looks::before(w, cx).page };
    let mut all = el().key("window").w_full().h_full().fill(ground);
    all = match stage(w) {
        Stage::Ready | Stage::Leaving => all.child(shell::view(w, cx)),
        Stage::Failed(why) => all.child(failed(w, why)),
        Stage::Starting => all,
    };
    if !ready && shell::frame(w).buttons {
        // The window can be moved and closed before there is anything in it.
        let strip = row().pin(Some(0.0), Some(0.0), Some(0.0), None).h(STRIP).justify_end().window_drag();
        all = all.child(strip.child(window_buttons::view(w, cx)));
    }
    all.children(overlays(w))
        .on_layout_tx(|w: &mut Window, area: [f32; 4], tx: &mut Tx| {
            let frame = w.the_mut::<Frame>();
            if frame.size != (area[2], area[3]) {
                frame.size = (area[2], area[3]);
                tx.request_poll();
            }
        })
        // Only the root of the window hears of this.
        .on_window_focus(|_: &mut Window, there: bool, _: &mut Tx| {
            if !there {
                spawn(session::flush_all());
            }
        })
        .on_any_press(|w: &mut Window, _: PointerButton, at: PointerEvent, tx: &mut Tx| {
            touch(w, tx);
            pane::press(w, at.window_x, at.window_y);
        })
        .on_key_preview(|w: &mut Window, _: &KeyEvent, tx: &mut Tx| {
            touch(w, tx);
            false
        })
}
