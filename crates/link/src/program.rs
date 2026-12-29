//! A program that this crate started. It ends when nobody holds it any more: asked first, then made to.
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{Program, kill_all, shell};
#[cfg(windows)]
pub use windows::{Program, kill_all, shell};

/// Starts it without a window of its own. Only Windows would show one.
#[cfg(any(windows, feature = "direct"))]
pub fn quiet(command: &mut tokio::process::Command) {
    #[cfg(windows)]
    command.creation_flags(windows::NO_WINDOW);
    #[cfg(unix)]
    let _ = command;
}
