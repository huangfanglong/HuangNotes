use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;

use crate::{Limits, Listing, Remote, RemoteError, RemoteObject, Result};

/// Keeps objects in memory. Clones share the same store, which lets a test run
/// several devices against one remote.
#[derive(Clone, Default)]
pub struct MemoryRemote {
    store: Arc<Mutex<Store>>,
}

#[derive(Default)]
struct Store {
    next: u64,
    objects: BTreeMap<u64, (String, Vec<u8>)>,
    offline: bool,
}

impl MemoryRemote {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes every call fail until switched back.
    pub fn set_offline(&self, offline: bool) {
        self.store.lock().offline = offline;
    }

    pub fn names(&self) -> Vec<String> {
        self.store.lock().objects.values().map(|(name, _)| name.clone()).collect()
    }

    pub fn bodies(&self) -> Vec<Vec<u8>> {
        self.store.lock().objects.values().map(|(_, body)| body.clone()).collect()
    }
}

fn check(store: &Store) -> Result<()> {
    if store.offline { Err(RemoteError::Offline("the test remote".into())) } else { Ok(()) }
}

#[async_trait]
impl Remote for MemoryRemote {
    fn limits(&self) -> Limits {
        Limits { max_object: 8 << 20, push_interval: 0, poll_interval: 1, settle: 0 }
    }

    async fn list(&self, cursor: Option<&str>) -> Result<Listing> {
        let store = self.store.lock();
        check(&store)?;
        let after = cursor.and_then(|c| c.parse::<u64>().ok()).unwrap_or(0);
        let objects = store
            .objects
            .range(after + 1..)
            .map(|(id, (name, body))| RemoteObject {
                name: name.clone(),
                locator: id.to_string(),
                size: body.len() as u64,
            })
            .collect();
        Ok(Listing { objects, cursor: Some(store.next.to_string()) })
    }

    async fn put(&self, name: &str, body: Vec<u8>) -> Result<RemoteObject> {
        let mut store = self.store.lock();
        check(&store)?;
        store.next += 1;
        let id = store.next;
        let size = body.len() as u64;
        store.objects.insert(id, (name.to_owned(), body));
        Ok(RemoteObject { name: name.to_owned(), locator: id.to_string(), size })
    }

    async fn get(&self, object: &RemoteObject) -> Result<Vec<u8>> {
        let store = self.store.lock();
        check(&store)?;
        object
            .locator
            .parse::<u64>()
            .ok()
            .and_then(|id| store.objects.get(&id))
            .map(|(_, body)| body.clone())
            .ok_or_else(|| RemoteError::Missing(object.name.clone()))
    }

    async fn delete(&self, objects: &[RemoteObject]) -> Result<()> {
        let mut store = self.store.lock();
        check(&store)?;
        for object in objects {
            if let Ok(id) = object.locator.parse::<u64>() {
                store.objects.remove(&id);
            }
        }
        Ok(())
    }
}
