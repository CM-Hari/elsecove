//! What the person has allowed: ports on the server, and single requests they typed themselves.
use crate::{head::Headers, secret::word};
use base::machine::Fault;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A crash elsewhere must not lock everybody out.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The ports on the server's localhost that pages may use. It can change at any moment and counts from the next request on.
#[derive(Debug, Default)]
pub struct Grants(Mutex<BTreeSet<u16>>);

impl Grants {
    pub fn new(ports: impl IntoIterator<Item = u16>) -> Self {
        Self(Mutex::new(ports.into_iter().collect()))
    }
    pub fn has(&self, port: u16) -> bool {
        lock(&self.0).contains(&port)
    }
    pub fn allow(&self, port: u16) {
        lock(&self.0).insert(port);
    }
    pub fn forbid(&self, port: u16) {
        lock(&self.0).remove(&port);
    }
    pub fn all(&self) -> Vec<u16> {
        lock(&self.0).iter().copied().collect()
    }
}

/// A request the person typed can claim to come from anywhere, so those labels say nothing about it. The app gives it a random pass, good only while that request is under way.
/// It skips the check of which page is asking, and nothing else. It is never sent on.
pub const PASS: &str = "x-own-pass";

#[derive(Debug, Default)]
pub(crate) struct Passes {
    open: Mutex<HashMap<String, u16>>,
    /// How many encrypted connections may be opened to a port the pages may not use.
    sealed: Mutex<HashMap<u16, u32>>,
}

/// Good for one request to one port, until it is dropped.
pub struct Pass {
    id: String,
    port: u16,
    sealed: bool,
    passes: Arc<Passes>,
}

impl Pass {
    /// What to put in the `x-own-pass` header.
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        lock(&self.passes.open).remove(&self.id);
        if self.sealed {
            lock(&self.passes.sealed).remove(&self.port);
        }
    }
}

impl Passes {
    /// What is encrypted cannot carry the pass, so there the next connection to that port counts instead.
    pub(crate) fn give(self: &Arc<Self>, port: u16, sealed: bool) -> Result<Pass, Fault> {
        let id = word()?;
        if sealed {
            lock(&self.sealed).insert(port, 1);
        } else {
            lock(&self.open).insert(id.clone(), port);
        }
        Ok(Pass { id, port, sealed, passes: self.clone() })
    }
    pub(crate) fn fits(&self, headers: &Headers, port: u16) -> bool {
        headers.text(PASS).is_some_and(|id| lock(&self.open).get(&id) == Some(&port))
    }
    /// Uses one up, if there is one.
    pub(crate) fn use_sealed(&self, port: u16) -> bool {
        match lock(&self.sealed).get_mut(&port) {
            Some(n) if *n > 0 => {
                *n -= 1;
                true
            }
            _ => false,
        }
    }
}
