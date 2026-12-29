//! Windows, menus and pages on Windows: windows of our own and WebView2, the engine that comes with the system. The same names as on the Mac, so the app does not notice
//! the difference.

// What has a place in a window is always made in here, so what it is made of needs no name outside.
#![allow(private_interfaces)]

mod bytes;
mod dialog;
mod fetch;
mod files;
mod glass;
mod hands;
mod menu;
mod page;
mod paint;
mod phone;
mod pipe;
mod profile;
mod run;
mod scene;
mod shot;
mod sockets;
mod tools;
mod view;
mod web;
mod window;

pub use bytes::{decode, unpack};
pub use dialog::{ask, choose_folder, save_as};
pub use fetch::{fetch, has_proxy};
pub use files::Wish;
pub use glass::Glass;
pub use hands::keys;
pub use menu::{menu_bar, pop};
pub use page::{Fence, Touched};
pub use phone::{Drawing, active, dark, displays, mouse, stamp};
pub use pipe::private_pipe;
pub use profile::{Profile, keep_in};
pub use run::{Main, copy, first, last_key, later, named, on_leaving, on_main, on_quitting, on_waking, quit, reveal, run, soon};
pub use shot::Shot;
pub use sockets::{owns, sockets};
pub use tools::{Layer, Tools};
pub use view::{Reply, View};
pub use window::Window;

/// Everything that has to be there is documented by Microsoft. A Runtime that is too old says so when a page is opened.
pub fn missing() -> Vec<String> {
    Vec::new()
}
