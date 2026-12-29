//! The app as it is, without an add-on.
// Windows opens a black window beside every program that does not say this. While the app is made, that window shows what it prints.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    app::run(None);
}
