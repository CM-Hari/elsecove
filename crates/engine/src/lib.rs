//! The only part that talks to the system and its web engine. Everything it offers is safe to call, and nothing in it knows what the app does.
//! `common` is what the systems share. `mac`, `linux` and `windows` offer the same things under the same names.
mod common;
#[cfg(any(not(windows), test))]
#[cfg_attr(windows, allow(dead_code))]
mod rules;
#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod windows;

pub use common::*;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(windows)]
pub use windows::*;
