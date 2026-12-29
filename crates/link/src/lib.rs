//! The connection to a machine: a server over the system's own ssh, or this computer. See README.md.
#[cfg(unix)]
pub mod channel;
mod command;
#[cfg(not(any(windows, feature = "direct")))]
mod folder;
#[cfg(all(test, not(any(windows, feature = "direct"))))]
mod golden;
pub mod hosts;
mod local;
#[cfg(any(windows, feature = "direct"))]
#[path = "direct/mod.rs"]
mod login;
#[cfg(not(any(windows, feature = "direct")))]
mod login;
#[cfg(unix)]
pub mod mux;
#[cfg(unix)]
mod packet;
mod program;
pub mod resolve;
mod shared;
mod ssh;

pub use local::ThisComputer;
#[cfg(any(windows, feature = "direct"))]
pub use login::{Ask, Asker, Channel, Session, Terminal};
pub use ssh::{News, Options, SshLink, State};

use std::sync::{Mutex, MutexGuard, PoisonError};

/// A lock that a crash in another task cannot block for good.
pub(crate) fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Kills every ssh and every command that is still running, and removes the folders of the control sockets.
/// Call it right before the app leaves in a way that drops nothing, such as `std::process::exit`, and when it crashes:
/// ssh must not stay logged in to a server without the app.
pub fn end_all() {
    program::kill_all();
    #[cfg(not(any(windows, feature = "direct")))]
    folder::remove_all();
}
