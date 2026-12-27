//! Reads a book aloud with a voice of the operating system.

use std::collections::VecDeque;

use huangnotes_base::tasks::waker;
use huangnotes_base::{Id, Window};
use rune::Tx;
use rune::speech::{Speech, SpeechEvent, SpeechOptions, UtteranceId};

use crate::views::read::{self, Place, ReadPage};

/// A paragraph of a page, and its words.
pub type Said = (Place, String);

pub struct Reader {
    /// Made when it is needed first, because that takes a moment.
    speech: Option<Speech>,
    page: Option<Id<ReadPage>>,
    rest: VecDeque<Said>,
    options: SpeechOptions,
    /// What is being said now.
    now: Option<(UtteranceId, Place)>,
}

impl Default for Reader {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Reader {
    /// With another voice than those of the system, for tests.
    pub fn new(speech: Option<Speech>) -> Self {
        Self { speech, page: None, rest: VecDeque::new(), options: SpeechOptions::new(), now: None }
    }

    /// The place of this page that is being read, while one is.
    pub fn place(&self, page: Id<ReadPage>) -> Option<Place> {
        self.now.filter(|_| self.page == Some(page)).map(|(_, place)| place)
    }

    pub fn stop(&mut self) {
        self.rest.clear();
        self.now = None;
        self.page = None;
        if let Some(speech) = &self.speech {
            speech.stop();
            speech.take_events();
        }
    }

    fn next(&mut self) {
        self.now = None;
        let (Some(speech), Some((place, words))) = (&self.speech, self.rest.pop_front()) else { return self.stop() };
        self.now = Some((speech.speak(words, &self.options), place));
    }
}

pub fn start(w: &mut Window, page: Id<ReadPage>, lines: Vec<Said>, language: &str) {
    let reader = w.the_mut::<Reader>();
    reader.stop();
    let speech = reader.speech.get_or_insert_with(|| Speech::with_waker(waker()));
    // Only voices on this device: others send the text to a company's server.
    let voices = speech.voices();
    let mut local = voices.iter().filter(|voice| voice.local_service);
    let wanted = language.split('-').next().unwrap_or_default().to_lowercase();
    let fitting = local.clone().find(|voice| voice.language.to_lowercase().starts_with(&wanted));
    let Some(voice) = fitting.or_else(|| local.next()) else {
        w.toast("There is no voice on this computer that could read aloud.");
        return;
    };
    reader.options = SpeechOptions::new().voice(&voice.id).language(&voice.language);
    reader.page = Some(page);
    reader.rest = lines.into();
    reader.next();
}

/// Goes on with the next line when one is done, and keeps it in view.
pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    let reader = w.the_mut::<Reader>();
    let (Some(speech), Some(page), Some((now, place))) = (&reader.speech, reader.page, reader.now) else {
        return false;
    };
    let done = |event: &SpeechEvent| match event {
        SpeechEvent::Finished { id } | SpeechEvent::Cancelled { id } | SpeechEvent::Failed { id, .. } => *id == now,
        _ => false,
    };
    let started = |event: &SpeechEvent| matches!(event, SpeechEvent::Started { id } if *id == now);
    let events = speech.take_events();
    let (started, done) = (events.iter().any(started), events.iter().any(done));
    if started {
        read::show(w, page, place, tx);
    }
    if done {
        w.the_mut::<Reader>().next();
    }
    done
}
