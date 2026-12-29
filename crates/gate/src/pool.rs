//! Connections that wait to be used again.
use crate::permits::lock;
use crate::policy::Profile;
use crate::wires::Line;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
use tokio::time::sleep;

/// Connections are shared only within one profile and one address.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub profile: Profile,
    pub host: String,
    pub port: u16,
}

type Wanted = oneshot::Sender<Line>;

struct Spot {
    turns: Arc<Semaphore>,
    /// Each of these is a task that watches over a resting connection and hands it over when asked.
    resting: Mutex<Vec<oneshot::Sender<Wanted>>>,
}

pub struct Pool {
    most: usize,
    spots: Mutex<HashMap<Key, Arc<Spot>>>,
}

/// The right to use one of the connections to an address.
pub struct Turn {
    spot: Arc<Spot>,
    _permit: Option<OwnedSemaphorePermit>,
}

impl Pool {
    pub fn new(most: usize) -> Self {
        Self { most, spots: Mutex::default() }
    }

    /// Lets go of every connection that rests.
    pub fn clear(&self) {
        lock(&self.spots).clear();
    }

    /// Waits until fewer than the most are in use.
    pub async fn turn(&self, key: &Key) -> Turn {
        let spot = {
            let mut spots = lock(&self.spots);
            if spots.len() > 200 {
                spots.retain(|_, s| Arc::strong_count(s) > 1 || lock(&s.resting).iter().any(|r| !r.is_closed()));
            }
            let fresh = || Arc::new(Spot { turns: Arc::new(Semaphore::new(self.most)), resting: Mutex::default() });
            spots.entry(key.clone()).or_insert_with(fresh).clone()
        };
        let _permit = spot.turns.clone().acquire_owned().await.ok();
        Turn { spot, _permit }
    }
}

impl Turn {
    /// A connection that was used before and is still good.
    pub async fn rested(&self) -> Option<Line> {
        loop {
            let ask = lock(&self.spot.resting).pop()?;
            let (to, from) = oneshot::channel();
            if ask.send(to).is_ok()
                && let Ok(line) = from.await
            {
                return Some(line);
            }
        }
    }

    pub fn rest(self, mut line: Line, keep: Duration) {
        let (ask, mut asked) = oneshot::channel::<Wanted>();
        let mut resting = lock(&self.spot.resting);
        resting.retain(|r| !r.is_closed());
        resting.push(ask);
        drop(resting);
        tokio::spawn(async move {
            // A server that says something now has ended the connection, or is up to something.
            tokio::select! {
                biased;
                to = &mut asked => if let Ok(to) = to { let _ = to.send(line); },
                _ = line.reader.more() => {}
                _ = sleep(keep) => {}
            }
        });
    }
}
