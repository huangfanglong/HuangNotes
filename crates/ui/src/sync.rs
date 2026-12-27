//! What the sync places say about themselves.

use huangnotes_base::time::ago;
use huangnotes_base::types::{RemoteKind, RemoteState, SyncStatus};
use huangnotes_base::words::{bytes, plural};

const MINUTE: i64 = 60_000;

/// What another program still has to upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Going {
    pub text: String,
    /// Every pause in writing brings something new, which is gone in seconds. This isn't.
    pub long: bool,
    pub late: bool,
}

/// A sync puts files into its folder; only then does another program begin to upload
/// them. Nothing while something more important is to be said.
pub fn uploading(remote: &SyncStatus, now: i64) -> Option<Going> {
    let going = remote.uploading.as_ref().filter(|going| going.files > 0 && remote.state == RemoteState::Idle)?;
    let who = if remote.kind == RemoteKind::OneDrive { "OneDrive is still uploading" } else { "Still uploading" };
    let waited = going.since.map_or(0, |since| now - since);
    Some(Going {
        text: format!("{who} {}, {}", plural(going.files, "file"), bytes(going.bytes)),
        long: waited > MINUTE,
        late: waited > 15 * MINUTE,
    })
}

/// The one place worth showing when there are several.
pub fn foremost(remotes: &[SyncStatus], now: i64) -> Option<&SyncStatus> {
    remotes.iter().min_by_key(|remote| {
        let rank = match remote.state {
            RemoteState::Attention => 0,
            RemoteState::Syncing => 2,
            RemoteState::Offline => 4,
            RemoteState::Idle => 6,
            RemoteState::Paused => 8,
        };
        rank - i32::from(uploading(remote, now).is_some())
    })
}

/// Where another computer's notes lie that this one could show and doesn't.
pub fn unmet(remotes: &[SyncStatus]) -> Option<&SyncStatus> {
    remotes.iter().find(|remote| remote.other.as_ref().is_some_and(|other| other.older && !other.apart))
}

/// A place in the settings.
pub fn describe(remote: &SyncStatus, now: i64) -> String {
    if let Some(message) = &remote.message {
        return message.clone();
    }
    match remote.state {
        RemoteState::Paused => return "Paused".into(),
        RemoteState::Syncing => return "Syncing now".into(),
        _ => {}
    }
    let going = uploading(remote, now);
    let waiting = match remote.waiting {
        0 => String::new(),
        count => format!(", {} waiting", plural(count, "change")),
    };
    let everywhere = if remote.uploading.is_some() && going.is_none() { " and uploaded" } else { "" };
    let synced = match remote.synced_at {
        Some(at) => format!("Synced{everywhere} {}{waiting}", ago(at, now.max(at))),
        None => format!("Not synced yet{waiting}"),
    };
    if let Some(going) = going {
        let advice = if going.late {
            "That takes longer than usual. Its icon beside the clock tells whether it is busy, paused or out of storage."
        } else {
            "Leave this computer on until that is done."
        };
        return format!("{synced}. {}. {advice}", going.text);
    }
    match remote.stored {
        0 => synced,
        stored => format!("{synced}. Takes up {} there.", bytes(stored)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use huangnotes_base::types::{Other, Uploading};

    const NOW: i64 = 1_798_200_000_000;

    fn place() -> SyncStatus {
        SyncStatus {
            id: 1,
            kind: RemoteKind::OneDrive,
            name: "mai@example.com".into(),
            synced_at: Some(NOW),
            stored: 12_300_000,
            uploading: Some(Uploading::default()),
            ..SyncStatus::default()
        }
    }

    fn busy(since: i64) -> SyncStatus {
        SyncStatus { uploading: Some(Uploading { files: 3, bytes: 1_200_000, since: Some(since) }), ..place() }
    }

    fn after(minutes: f64) -> i64 {
        NOW - (minutes * 60_000.0) as i64
    }

    #[test]
    fn what_is_uploaded_is_said_as_long_as_there_is_something() {
        let text = "OneDrive is still uploading 3 files, 1.2 MB".into();
        assert_eq!(uploading(&busy(NOW), NOW), Some(Going { text, long: false, late: false }));
        let folder = SyncStatus {
            kind: RemoteKind::Folder,
            uploading: Some(Uploading { files: 1, bytes: 900, since: Some(NOW) }),
            ..place()
        };
        assert_eq!(uploading(&folder, NOW).unwrap().text, "Still uploading 1 file, 1 KB");
        assert_eq!(uploading(&place(), NOW), None);
        assert_eq!(uploading(&SyncStatus { uploading: None, ..place() }, NOW), None);
        // It stands back when something else is wrong.
        assert_eq!(uploading(&SyncStatus { state: RemoteState::Offline, ..busy(NOW) }, NOW), None);
    }

    #[test]
    fn it_gets_louder_after_a_minute_and_gives_advice_after_a_quarter_of_an_hour() {
        let going = |minutes| uploading(&busy(after(minutes)), NOW).unwrap();
        assert_eq!([going(0.5).long, going(2.0).long, going(2.0).late, going(16.0).late], [false, true, false, true]);
        assert!(describe(&busy(after(2.0)), NOW).contains("Leave this computer on"));
        assert!(describe(&busy(after(16.0)), NOW).contains("out of storage"));
    }

    #[test]
    fn everything_is_uploaded_only_where_that_is_known() {
        assert_eq!(describe(&place(), NOW), "Synced and uploaded just now. Takes up 12.3 MB there.");
        let telegram = SyncStatus { kind: RemoteKind::Telegram, uploading: None, ..place() };
        assert_eq!(describe(&telegram, NOW), "Synced just now. Takes up 12.3 MB there.");
        let new = SyncStatus { synced_at: None, stored: 0, waiting: 2, ..place() };
        assert_eq!(describe(&new, NOW), "Not synced yet, 2 changes waiting");
    }

    #[test]
    fn the_place_that_is_not_finished_shows_among_several() {
        let busy = SyncStatus { id: 2, ..busy(NOW) };
        let offline = SyncStatus { id: 3, state: RemoteState::Offline, ..place() };
        assert_eq!(foremost(&[place(), busy.clone()], NOW).unwrap().id, 2);
        assert_eq!(foremost(&[busy, offline], NOW).unwrap().id, 3);
        assert!(foremost(&[], NOW).is_none());
    }

    #[test]
    fn notes_of_another_computer_count_only_where_this_one_can_get_them() {
        let with = |id, older, apart| SyncStatus {
            id,
            other: Some(Other { id: "x".into(), created_at: NOW, older, apart }),
            ..place()
        };
        let (newer, apart, waiting) = (with(1, false, false), with(2, true, true), with(3, true, false));
        assert!(unmet(&[place(), newer.clone(), apart]).is_none());
        assert_eq!(unmet(&[place(), newer, waiting]).unwrap().id, 3);
    }
}
