//! Pictures, videos and sound in a text.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

use huangnotes_base::fonts::{NORMAL, T1, T3, numeral, ui};
use huangnotes_base::pictures::{self, Picture};
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::{On, icon_button};
use huangnotes_base::{Id, Window, api, tasks, with};
use rune::text::measure;
use rune::{Cursor, Drag, El, Player, SurfaceFit, Tx, col, el, row, text};
use serde_json::json;

use super::block::{Block, Rect};
use super::text::Text;
use super::{act, paste};
use crate::clip::FETCH;
use crate::model::{Kind, Node};

/// The widest copy of a picture that a page can show sharply.
const WIDEST: u32 = 1920;

enum State {
    Asked,
    Missing(String),
    Here(Player),
}

/// What plays in a text, by the block that it is in.
#[derive(Default)]
pub struct Players {
    all: RefCell<HashMap<u64, (String, State)>>,
    /// The clocks beside them are being moved on.
    ticks: Cell<bool>,
}

impl Players {
    /// Stops what plays in blocks that are gone.
    pub fn keep(&self, blocks: &dyn Fn(u64) -> bool) {
        self.all.borrow_mut().retain(|id, (_, state)| {
            let stays = blocks(*id);
            if let (State::Here(player), false) = (state, stays) {
                player.pause();
            }
            stays
        });
    }

    pub fn pause(&self) {
        self.here().iter().for_each(Player::pause);
    }

    fn here(&self) -> Vec<Player> {
        let all = self.all.borrow();
        all.values()
            .filter_map(|(_, state)| if let State::Here(player) = state { Some(player.clone()) } else { None })
            .collect()
    }
}

/// Draws the page anew a few times in a second while something plays, for its clock.
fn tick(id: Id<Text>, players: &Players) {
    if players.ticks.replace(true) {
        return;
    }
    tasks::spawn(async move {
        let mut plays = true;
        while plays {
            tasks::sleep(Duration::from_millis(200)).await;
            let still = move |w: &mut Window, _: &mut Tx| {
                let Some(part) = w.get(id) else { return false };
                let plays = part.players.here().iter().any(Player::is_playing);
                part.players.ticks.set(plays);
                plays
            };
            plays = with(still).await;
        }
    });
}

fn at(rect: Rect) -> El {
    el().absolute(rect.x, rect.y).size(rect.w, rect.h)
}

/// The picture, video or sound of a figure.
pub fn media(id: Id<Text>, part: &Text, block: &Block, rect: Rect, w: &Window) -> El {
    let t = &w.theme;
    let attrs = block.node.attrs();
    let file = attrs.text("file");
    let base = at(rect).key(format!("media-{}", block.id));
    if file.starts_with(FETCH) {
        if !part.fetching.contains(file) && !part.is_readonly() {
            // It was left alone when the note was closed. Now it is fetched once more.
            let file = file.to_owned();
            tasks::spawn(async move {
                with(move |w, _| act::on(id, w, |part, _| paste::fetch(id, part, &file, None))).await;
            });
        }
        return base.child(message(t, "Fetching the picture…", None));
    }
    let alt = attrs.text("alt").to_owned();
    if attrs.text("media") == "image" {
        let base = base.role("img").label(if alt.is_empty() { "Picture".to_owned() } else { alt });
        return match pictures::state(w, file, WIDEST) {
            Picture::Asked => base,
            Picture::Here(image) => {
                keep_size(id, block, image.size());
                base.pixels_fit(image.pixels(), SurfaceFit::Fit)
            }
            Picture::Missing => base.child(message(t, "This file isn’t on this device yet.", Some(id))),
            Picture::Broken => {
                base.child(message(t, "This file can’t be shown. It may be damaged or of an unknown kind.", Some(id)))
            }
        };
    }
    let sound = attrs.text("media") == "audio";
    let mut all = part.players.all.borrow_mut();
    let entry = all.entry(block.id).or_insert_with(|| {
        start(id, block.id, file.to_owned(), &block.node);
        (file.to_owned(), State::Asked)
    });
    if entry.0 != file {
        *entry = (file.to_owned(), State::Asked);
        start(id, block.id, file.to_owned(), &block.node);
    }
    match &entry.1 {
        State::Asked => base.radius(6.0).fill(t.panel),
        State::Missing(why) => base.child(message(t, why, Some(id))),
        State::Here(player) => {
            player.set_looping(attrs.flag("loop"));
            if player.is_playing() {
                tick(id, &part.players);
            }
            let bar = controls(player, if sound { rect.w } else { inside(rect) }, t);
            if sound { base.child(bar.h_full()) } else { video(base, player, bar, rect, t) }
        }
    }
}

/// How wide the controls in a video are.
fn inside(rect: Rect) -> f32 {
    (rect.w - 16.0).max(120.0)
}

fn video(base: El, player: &Player, bar: El, rect: Rect, t: &Theme) -> El {
    let picture = el().absolute(0.0, 0.0).size(rect.w, rect.h).fill(t.well).video(player, SurfaceFit::Fit);
    base.child(picture).child(el().absolute(8.0, (rect.h - 44.0).max(0.0)).w(inside(rect)).child(bar))
}

/// A box instead of something that can't be shown.
fn message(t: &Theme, words: &str, again: Option<Id<Text>>) -> El {
    let mut line = row()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .gap(12.0)
        .px(20.0)
        .radius(6.0)
        .border(1.0, t.line_strong)
        .child(text(words.to_owned()).font(ui(T3, NORMAL)).color(t.ink_2).wrap().shrink());
    if let Some(id) = again {
        let words = text("Try again").font(ui(T3, NORMAL)).color(t.accent);
        let button = col().child(words).child(el().w_full().h(1.0).fill(t.accent));
        let button = el()
            .key("again")
            .role("button")
            .label("Try again")
            .cursor(Cursor::Pointer)
            .focusable(true)
            .press_on_return()
            .child(button);
        line = line.child(button.on_press(move |w: &mut Window, _: &mut Tx| {
            pictures::retry(w);
            if let Some(part) = w.get_mut(id) {
                part.players.all.get_mut().retain(|_, (_, state)| !matches!(state, State::Missing(_)));
            }
        }));
    }
    line
}

/// Opens a video or sound that a page shows for the first time.
fn start(id: Id<Text>, block: u64, file: String, node: &Node) {
    let sound = node.attrs().text("media") == "audio";
    let (looping, by_itself, muted) =
        (node.attrs().flag("loop"), node.attrs().flag("autoplay"), node.attrs().flag("muted"));
    let sized = node.attrs().number("width").is_some();
    tasks::spawn(async move {
        let state = match api::stream(&file).await {
            Ok(stream) => {
                let player = if sound { Player::audio_stream(stream) } else { Player::stream(stream) };
                player.set_waker(tasks::waker());
                player.set_looping(looping);
                player.set_muted(muted || by_itself);
                player.preload();
                if by_itself {
                    player.play();
                }
                State::Here(player)
            }
            Err(error) => State::Missing(error.message),
        };
        let player = match &state {
            State::Here(player) if !sound && !sized => Some(player.clone()),
            _ => None,
        };
        with(move |w, _| {
            if let Some(entry) = w.get_mut(id).and_then(|part| part.players.all.get_mut().get_mut(&block)) {
                entry.1 = state;
            }
        })
        .await;
        // The size of a video isn't known when it is added. It is kept once it is.
        let Some(player) = player else { return };
        for _ in 0..200 {
            if let Some((width, height)) = player.natural_size().filter(|(w, h)| *w > 0 && *h > 0) {
                with(move |w, _| note_size(w, id, block, width, height)).await;
                break;
            }
            tasks::sleep(Duration::from_millis(100)).await;
        }
    });
}

fn keep_size(id: Id<Text>, block: &Block, size: Option<[u32; 2]>) {
    let Some([width, height]) = size.filter(|_| block.node.attrs().number("width").is_none()) else { return };
    let block = block.id;
    tasks::spawn(async move { with(move |w, _| note_size(w, id, block, width, height)).await });
}

/// Writes down how large something is. That isn't an edit that can be undone.
fn note_size(w: &mut Window, id: Id<Text>, block: u64, width: u32, height: u32) {
    let Some(part) = w.get_mut(id) else { return };
    let pos = part.flow.borrow().place_of(block);
    let Some(pos) = pos.filter(|_| !part.is_readonly()) else { return };
    let node = part
        .state
        .doc()
        .node_at(pos)
        .filter(|node| node.kind() == Kind::Figure && node.attrs().number("width").is_none());
    let Some(node) = node.cloned() else { return };
    let mut attrs = node.attrs().value();
    (attrs["width"], attrs["height"]) = (json!(width), json!(height));
    let mut edit = part.state.edit();
    edit.outside().set_attrs(pos, &attrs);
    part.state.apply(edit);
    part.noticed();
}

fn clock(seconds: f64) -> String {
    let all = seconds.max(0.0) as u64;
    if all >= 3600 {
        format!("{}:{:02}:{:02}", all / 3600, all / 60 % 60, all % 60)
    } else {
        format!("{}:{:02}", all / 60, all % 60)
    }
}

fn controls(player: &Player, room: f32, t: &Theme) -> El {
    let playing = player.is_playing();
    let (time, length) = (player.time(), player.duration().unwrap_or(0.0));
    let button = |name: &str, label: &str, work: fn(&Player)| {
        let player = player.clone();
        icon_button(t, On::Page, name, label, 18.0, false)
            .key(name.to_owned())
            .on_press(move |_: &mut Window| work(&player))
    };
    let play = if playing { button("pause", "Pause", Player::pause) } else { button("play", "Play", Player::play) };
    let sound = if player.muted() {
        button("speaker-simple-slash", "Sound on", |p| p.set_muted(false))
    } else {
        button("speaker-high", "Sound off", |p| p.set_muted(true))
    };
    let part = if length > 0.0 { (time / length).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let words = format!("{} / {}", clock(time), clock(length));
    // As if every digit were as wide as the widest, so that the line keeps its length.
    let wide = measure(&words, &[], numeral(T1, NORMAL), None).0.ceil() + 2.0;
    let track = (room - wide - 92.0).max(40.0);
    let seeker = player.clone();
    let line = el()
        .key("time")
        .role("slider")
        .label("Position")
        .size(track, 20.0)
        .cursor(Cursor::Pointer)
        .child(el().absolute(0.0, 8.0).size(track, 4.0).radius(2.0).fill(t.line_strong))
        .child(el().absolute(0.0, 8.0).size(track * part, 4.0).radius(2.0).fill(t.accent))
        .child(el().absolute(track * part - 5.0, 5.0).size(10.0, 10.0).radius(5.0).fill(t.accent))
        .on_drag(move |_: &mut Window, drag: &mut Drag, _: &mut Tx| {
            if let Some(length) = seeker.duration() {
                seeker.seek(f64::from((drag.x / drag.w.max(1.0)).clamp(0.0, 1.0)) * length);
            }
        });
    row()
        .key("controls")
        .w_full()
        .h(36.0)
        .px(6.0)
        .gap(6.0)
        .items_center()
        .radius(8.0)
        .fill(t.panel.alpha(0.94))
        .border(1.0, t.line)
        .child(play)
        .child(line)
        .child(text(words).font(numeral(T1, NORMAL)).color(t.ink_2).w(wide))
        .child(sound)
}
