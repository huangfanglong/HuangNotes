//! How the sync is getting on: a sign in the bar, and a line below the tree when there is
//! something to read.

use huangnotes_base::Window;
use huangnotes_base::fonts::{NORMAL, T2, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::time::{ago, now};
use huangnotes_base::types::{RemoteState, Step};
use huangnotes_base::ui::{On, R2};
use rune::{El, Side, Tx, row, text};

use crate::commands::sync_now;
use crate::state::library::library;
use crate::state::workspace::{View, workspace_mut};
use crate::sync::{foremost, unmet, uploading};
use crate::views::parts::tool;
use crate::views::settings::Section;

struct Says {
    text: String,
    /// What a press does, or what is wrong.
    does: String,
    icon: &'static str,
    /// Worth a line of its own.
    loud: bool,
    attention: bool,
    /// A press leads to the settings.
    settings: bool,
}

fn says(w: &Window) -> Says {
    let (remotes, now) = (&library(w).remotes[..], now());
    let Some(worst) = foremost(remotes, now) else {
        return Says {
            text: "On this device only".into(),
            does: "Set up sync with your other devices".into(),
            icon: "desktop",
            loud: false,
            attention: false,
            settings: true,
        };
    };
    let attention = worst.state == RemoteState::Attention;
    // Everything may be in sync, and still not show what another computer has.
    if unmet(remotes).is_some() && !attention {
        return Says {
            text: "Another computer’s notes are waiting".into(),
            does: "It stored them separately. Bring them together in the settings".into(),
            icon: "cloud",
            loud: true,
            attention: false,
            settings: true,
        };
    }
    let going = uploading(worst, now);
    let steps = worst.progress.as_ref().filter(|progress| progress.total > 1);
    let text = match (worst.state, steps, &going) {
        (RemoteState::Attention, ..) => "Sync needs your attention".into(),
        (RemoteState::Offline, ..) => "Offline. Changes will wait".into(),
        (RemoteState::Paused, ..) => "Sync is paused".into(),
        (RemoteState::Syncing, Some(progress), _) => {
            let verb = match progress.step {
                Step::Receiving => "Receiving",
                Step::Sending => "Sending",
                Step::SendingFiles => "Sending files",
                Step::ReceivingFiles => "Receiving files",
            };
            format!("{verb} {} of {}", progress.done, progress.total)
        }
        (RemoteState::Syncing, None, _) => "Syncing".into(),
        (RemoteState::Idle, _, Some(going)) => going.text.clone(),
        (RemoteState::Idle, ..) => {
            let synced = if worst.uploading.is_some() { "Synced and uploaded" } else { "Synced" };
            worst.synced_at.map_or("Not synced yet".into(), |at| format!("{synced} {}", ago(at, now.max(at))))
        }
    };
    // The check mark comes when everything is uploaded, so that it is safe to go.
    let icon = match worst.state {
        _ if going.is_some() => "cloud",
        RemoteState::Attention => "warning",
        RemoteState::Offline => "cloud-slash",
        RemoteState::Paused => "pause",
        RemoteState::Syncing => "arrows-clockwise",
        RemoteState::Idle => "cloud-check",
    };
    let loud = attention
        || worst.state == RemoteState::Offline
        || (worst.state == RemoteState::Syncing && steps.is_some())
        || going.is_some_and(|going| going.long);
    Says {
        text,
        does: worst.message.clone().unwrap_or_else(|| "Sync now".into()),
        icon,
        loud,
        attention,
        settings: attention || worst.state == RemoteState::Paused,
    }
}

fn press(w: &mut Window, tx: &mut Tx) {
    if says(w).settings {
        workspace_mut(w).visit(View::Settings(Some(Section::Sync)));
    } else {
        sync_now(w, tx);
    }
}

/// Only the sign, for the bar.
pub fn small(w: &Window) -> El {
    let (t, says) = (&w.theme, says(w));
    let words = format!("{}\n{}", says.text, says.does);
    let ink = if says.attention { t.warn } else { t.ink_2 };
    tool(t, On::Frame, says.icon, &words, 20.0, ink).size(36.0, 36.0).key("sync").help_side(Side::Right).on_press(press)
}

pub fn view(w: &Window) -> Option<El> {
    let (t, says) = (&w.theme, says(w));
    says.loud.then(|| {
        row()
            .key("sync-line")
            .role("button")
            .label(says.text.clone())
            .help(says.does)
            .focusable(true)
            .press_on_return()
            .h(32.0)
            .mx(8.0)
            .mb(8.0)
            .px(8.0)
            .gap(8.0)
            .items_center()
            .radius(R2)
            .hover_fill(t.side_over)
            .on_press(press)
            .child(glyph(says.icon, 16.0, t.ink_2))
            .child(text(says.text).font(ui(T2, NORMAL)).color(t.ink_2).truncate().a11y_hidden())
    })
}
