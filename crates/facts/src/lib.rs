//! What a machine is doing: the apps that run on it, how busy it is, and what goes in and out. See README.md.
pub mod apps;
pub mod beats;
pub mod health;
mod js;
#[cfg(not(windows))]
mod own;
#[cfg(windows)]
#[path = "windows.rs"]
mod own;
pub mod pulse;
mod shared;
pub mod traffic;

#[cfg(windows)]
pub use own::{Socket, own_apps, own_connections};
