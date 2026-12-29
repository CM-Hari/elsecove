//! Windows, menus and pages on Linux: GTK 4 and its WebKit. The same names as on the Mac, so the app does not notice the difference.
mod bytes;
mod dialog;
mod fetch;
mod files;
mod glass;
mod hands;
mod menu;
mod page;
mod phone;
mod profile;
mod run;
mod shot;
mod sockets;
mod stage;
mod tools;
mod view;
mod window;

pub use bytes::{decode, unpack};
pub use dialog::{ask, choose_folder, save_as};
pub use fetch::fetch;
pub use files::Wish;
pub use glass::Glass;
pub use hands::keys;
pub use menu::{menu_bar, pop};
pub use page::{Fence, Touched};
pub use phone::{Drawing, active, dark, displays, mouse, stamp};
pub use profile::{Profile, keep_in};
pub use run::{Main, copy, first, last_key, later, named, on_leaving, on_main, on_quitting, on_waking, quit, reveal, run, soon};
pub use shot::Shot;
pub use sockets::owns;
pub use tools::{Layer, Tools};
pub use view::{Reply, View};
pub use window::Window;

/// Everything used here is documented by GTK and WebKit, so nothing can be missing once the program starts.
pub fn missing() -> Vec<String> {
    Vec::new()
}
