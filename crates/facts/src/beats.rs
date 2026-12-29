//! The last five minutes of a machine, as its start page shows them. They are kept, so the line is still there when you come back.
use crate::{
    js,
    pulse::{Flow, Now, Room},
};
use serde::Serialize;
use std::collections::VecDeque;

const KEEP: f64 = 5.0 * 60e3;
/// Far more than five minutes hold. Only a machine that speaks much more often than it was asked to gets here.
const MOST: usize = 1000;

/// How busy the processor was at a moment, given in milliseconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Beat {
    #[serde(serialize_with = "js::write")]
    pub at: f64,
    #[serde(serialize_with = "js::write")]
    pub cpu: f64,
}

/// The rest of the latest reading, as short as the start page needs it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Glance {
    pub cores: usize,
    pub memory: Option<Room>,
    pub net: Flow,
}

/// As JSON, `Beats` is what the screens read as `startPage.machine`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Beats {
    beats: VecDeque<Beat>,
    now: Option<Glance>,
}

impl Beats {
    /// Keeps a reading that arrived at `at`, in milliseconds since 1970.
    pub fn add(&mut self, at: f64, now: &Now) {
        self.beats.retain(|b| at - b.at < KEEP);
        if self.beats.len() >= MOST {
            self.beats.pop_front();
        }
        self.beats.push_back(Beat { at, cpu: now.cpu });
        self.now = Some(Glance { cores: now.cores.len(), memory: now.memory, net: now.net });
    }

    /// What the event `pulse` carries: the same with only the latest beat.
    pub fn latest(&self) -> Self {
        Self { beats: self.beats.back().copied().into_iter().collect(), now: self.now.clone() }
    }

    /// Forgets everything, as when a server is disconnected.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}
