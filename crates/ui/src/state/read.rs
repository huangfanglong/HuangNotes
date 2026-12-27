//! What a page shows of the library, read again when the library has changed.

use std::hash::{DefaultHasher, Hash, Hasher};

use huangnotes_base::tasks::spawn;
use huangnotes_base::{Window, api, with};
use serde::de::DeserializeOwned;
use serde_json::Value;

#[derive(Debug)]
pub struct Reading<T> {
    /// Nothing until it was read for the first time.
    pub value: Option<T>,
    /// What it was read for last.
    key: Option<u64>,
    /// What the value was read for.
    of: Option<u64>,
}

impl<T> Default for Reading<T> {
    fn default() -> Self {
        Self { value: None, key: None, of: None }
    }
}

impl<T> Reading<T> {
    /// Has it read once more, whatever for.
    pub fn stale(&mut self) {
        self.key = None;
    }

    /// Whether the answer to the last question is there.
    pub fn is_current(&self) -> bool {
        self.key.is_some() && self.of == self.key
    }
}

/// What to do with an answer that isn't there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Tell,
    Ignore,
}

/// Calls the core if `key` is another than last time. `find` leads to the place for the
/// answer, which may be gone by then.
pub fn read<T: DeserializeOwned + 'static>(
    w: &mut Window,
    find: impl Fn(&mut Window) -> Option<&mut Reading<T>> + 'static,
    key: impl Hash,
    fault: Fault,
    command: &'static str,
    args: impl FnOnce() -> Value,
) {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    let key = Some(hasher.finish());
    let Some(reading) = find(w).filter(|reading| reading.key != key) else { return };
    reading.key = key;
    let args = args();
    spawn(async move {
        let answer = api::call::<T>(command, args).await;
        with(move |w, _| {
            // A slow answer must not replace a newer one.
            let Some(reading) = find(w).filter(|reading| reading.key == key) else { return };
            match answer {
                Ok(value) => (reading.value, reading.of) = (Some(value), key),
                Err(error) if fault == Fault::Tell => w.fail(&error),
                Err(_) => {}
            }
        })
        .await;
    });
}
