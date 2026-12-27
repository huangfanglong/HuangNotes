//! Saving a sketch, or a part of it, as a picture.

use std::path::PathBuf;

use futures::channel::oneshot;
use huangnotes_base::ui::dialog::Dialog;
use huangnotes_base::ui::{self, Plain, R2, Solid, labelled};
use huangnotes_base::{CallError, Id, Window, api, attempt, tasks, with};
use rune::{El, FileDialogOptions, Tx, col, el};
use serde_json::{Value, json};

use super::{Does, Open, act, key};
use crate::clipboard;
use crate::embed;
use crate::export::{Export, Part};
use crate::format;
use crate::state::Sketch;

const ROOM: (f64, f64) = (436.0, 220.0);

/// What was chosen the last time, besides what the picture is like.
#[derive(Clone, Copy, Debug, Default)]
pub struct Save {
    /// Only what is selected.
    pub picked: bool,
    /// The drawing is in the picture, so that it can be taken out again.
    pub with_drawing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Png,
    Svg,
}

impl Kind {
    fn end(self) -> &'static str {
        if self == Self::Png { "png" } else { "svg" }
    }
}

impl Sketch {
    pub(super) fn open_save(&mut self, _: Id<Self>, _: &mut Tx) {
        if self.scene.live().next().is_some() {
            self.ui.save.picked = !self.picked.is_empty();
            self.ui.open = Some(Open::Save);
        }
    }
}

/// The sketch as a file of Excalidraw, to be kept inside of its picture.
async fn drawing(part: &Part) -> Value {
    let elements: Vec<Value> = part.scene.live().map(|one| format::write(one)).collect();
    let files = clipboard::files_of(clipboard::pictures_of(&part.pictures, part.scene.all())).await;
    json!({
        "type": "excalidraw",
        "version": 2,
        "source": "HuangNotes",
        "elements": elements,
        "appState": { "gridSize": 20, "gridStep": 5, "gridModeEnabled": false, "viewBackgroundColor": &*part.background },
        "files": files,
    })
}

async fn made(part: &Part, kind: Kind, how: Export, with_drawing: bool) -> api::Result<Vec<u8>> {
    let scene = if with_drawing { Some(drawing(part).await) } else { None };
    match kind {
        Kind::Png => {
            let png = part.png(&how).await?;
            Ok(scene.and_then(|scene| embed::into_png(&png, &scene)).unwrap_or(png))
        }
        Kind::Svg => {
            let svg = part.svg(&how).await;
            Ok(scene.map_or(svg.clone(), |scene| embed::into_svg(&svg, &scene)).into_bytes())
        }
    }
}

/// Asks where to save a file. Nothing if the user backed out.
async fn choose_path(kind: Kind) -> api::Result<Option<PathBuf>> {
    let (send, receive) = oneshot::channel();
    with(move |_, tx| {
        let options =
            FileDialogOptions { file_name: Some(format!("Sketch.{}", kind.end())), ..FileDialogOptions::new() }
                .filter(kind.end().to_uppercase(), &[kind.end()]);
        tx.save_file(options, move |_: &mut Window, answer, _| drop(send.send(answer)));
    })
    .await;
    match receive.await {
        // Not every system adds the end by itself.
        Ok(Ok(path)) => {
            Ok(path.map(|path| if path.extension().is_some() { path } else { path.with_extension(kind.end()) }))
        }
        Ok(Err(error)) => Err(CallError::new("dialog", format!("The dialog couldn't be shown ({error})."))),
        Err(_) => Ok(None),
    }
}

/// Writes a file beside the window.
async fn write(path: PathBuf, bytes: Vec<u8>) -> api::Result<()> {
    let (reply, answer) = tasks::answer();
    let work = move || reply.send(std::fs::write(path, bytes).map_err(|error| error.to_string()));
    let started = rune::task::spawn("save", work).is_ok();
    match if started { answer.await } else { None } {
        Some(Ok(())) => Ok(()),
        Some(Err(error)) => Err(CallError::new("save", format!("The picture couldn't be saved ({error})."))),
        None => Err(CallError::new("save", "The picture couldn't be saved.")),
    }
}

fn save(sketch: &mut Sketch, kind: Kind) {
    let (part, how, with_drawing) = (sketch.part(sketch.ui.save.picked), sketch.export, sketch.ui.save.with_drawing);
    sketch.close();
    attempt(async move {
        let Some(path) = choose_path(kind).await? else { return Ok(()) };
        write(path, made(&part, kind, how, with_drawing).await?).await?;
        with(|w, _| w.toast("Saved the picture.")).await;
        Ok(())
    });
}

pub fn view(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> El {
    let t = &w.theme;
    let (how, own) = (sketch.export, sketch.ui.save);
    let part = sketch.part(own.picked);
    let paper = crate::colour::shown("#ffffff", how.dark).color();
    let shown =
        el().w_full().h(ROOM.1 as f32 + 20.0).center().radius(R2).fill(paper).border(1.0, t.line).clip_rounded(R2);
    let shown = shown
        .role("img")
        .label("What the picture will look like")
        .child(part.small(&how, ROOM.0 - 20.0, ROOM.1).inert());
    let switch = |on: bool, label: &str, help: Option<&str>, name: &str, set: fn(&mut Sketch, bool)| {
        ui::toggle(t, on, label, help).key(key(id, name)).does(id, move |sketch, _, _| set(sketch, !on))
    };
    let mut choices = col().w_full();
    if !sketch.picked.is_empty() {
        choices = choices.child(switch(own.picked, "Only the selection", None, "save-picked", |sketch, on| {
            sketch.ui.save.picked = on
        }));
    }
    if &*sketch.background != crate::element::TRANSPARENT {
        choices = choices.child(switch(how.background, "Background", None, "save-background", |sketch, on| {
            sketch.export.background = on
        }));
    }
    choices =
        choices.child(switch(how.dark, "Dark", None, "save-dark", |sketch, on| sketch.export.dark = on)).child(switch(
            own.with_drawing,
            "With the drawing in it",
            Some("Dropped on a sketch, the picture becomes a drawing again."),
            "save-drawing",
            |sketch, on| sketch.ui.save.with_drawing = on,
        ));
    let scales = [1.0, 2.0, 3.0].map(|scale| {
        let label = format!("{scale}×");
        ui::segment(t, &label, how.scale == scale)
            .key(label.clone())
            .does(id, move |sketch, _, _| sketch.export.scale = scale)
    });
    let scale = labelled(t, "Size", rune::row().child(ui::segments(t, "Size", scales)), None, None);
    let body = col().w_full().gap(14.0).child(shown).child(choices).child(scale);
    let button =
        |make, icon: &str, label: &str, name: &str| ui::icon_text_button(t, make, Some(icon), label).key(key(id, name));
    let actions = vec![
        button(Plain, "copy", "Copy", "save-copy").does(id, |sketch, w, _| {
            sketch.copy_part(w);
            sketch.close();
        }),
        button(Plain, "download-simple", "Save as SVG…", "save-svg").does(id, |sketch, _, _| save(sketch, Kind::Svg)),
        button(Solid, "download-simple", "Save as PNG…", "save-png").does(id, |sketch, _, _| save(sketch, Kind::Png)),
    ];
    let close = move |w: &mut Window, tx: &mut Tx| {
        act(id, w, tx, |sketch, _, _| sketch.close());
        tx.focus(key(id, "canvas"), false);
    };
    Dialog::new("sketch-save", "Save as a picture").width(480.0).build(t, body, actions, close)
}
