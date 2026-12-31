//! The menu bar: the same items, words and keys as in the original app.
use crate::{
    addon::About,
    app::{App, with},
    screens::NAME,
};
use engine::{Item, Main, Role, menu_bar};
use serde_json::{Value, json};

/// Half a step of Chromium's zoom level.
const STEP: f64 = 1.095_445_115_010_332_2;
/// The only item that still does what it says while the welcome is open.
const QUIT: &str = "cmd+q";

fn call(label: &str, key: &'static str, f: impl Fn(&mut App) + 'static) -> Item {
    Item::call(label, key, move || {
        with(|a| if a.welcoming && key != QUIT { a.tell("key", &json!(key)) } else { f(a) });
    })
}

fn act(label: &str, key: &'static str, kind: &'static str, data: Value) -> Item {
    call(label, key, move |a| a.chosen(kind, &data))
}

pub fn set(main: Main, add_on: Option<&About>) {
    let line = Item::line;
    let none = || Value::Null;
    const TABS: [&str; 9] = ["cmd+1", "cmd+2", "cmd+3", "cmd+4", "cmd+5", "cmd+6", "cmd+7", "cmd+8", "cmd+9"];
    const SPACES: [&str; 9] = ["ctrl+1", "ctrl+2", "ctrl+3", "ctrl+4", "ctrl+5", "ctrl+6", "ctrl+7", "ctrl+8", "ctrl+9"];

    let mut spaces = vec![
        call("Next space", "alt+cmd+right", |a| a.step_space(1)),
        call("Previous space", "alt+cmd+left", |a| a.step_space(-1)),
        act("Start page", "shift+cmd+h", "home", none()),
        line(),
        call("Connect to a server…", "cmd+k", |a| a.tell("servers", &Value::Null)),
        act("Open websites from…", "", "exitMenu", none()),
    ];
    spaces.extend((1..=9).map(|n| call(&format!("Space {n}"), SPACES[n - 1], move |a| a.nth_space(n)).hidden()));

    let mut window = vec![
        Item::role("Minimize", Role::Minimize),
        Item::role("Zoom", Role::Zoom),
        line(),
        call("Next tab", "ctrl+tab", |a| a.step_tab(1)),
        call("Previous tab", "ctrl+shift+tab", |a| a.step_tab(-1)),
    ];
    window.extend((1..=9).map(|n| call(&format!("Tab {n}"), TABS[n - 1], move |a| a.nth_tab(n)).hidden()));

    let mut view = vec![act("Collapse or expand sidebar", "cmd+s", "side", none())];
    view.extend(add_on.map(|x| {
        call(&x.name, x.keys, |a| {
            if a.on_extra() {
                a.chosen("home", &Value::Null);
            } else {
                a.open_extra(&a.space.clone(), "");
            }
        })
    }));
    view.extend([
        line(),
        act("Reload", "cmd+r", "reload", none()),
        call("Reload without cache", "shift+cmd+r", |a| a.reload_all()),
        line(),
        call("Zoom in", "cmd+=", |a| a.zoom(Some(STEP))),
        call("Zoom out", "cmd+-", |a| a.zoom(Some(1. / STEP))),
        call("Actual size", "cmd+0", |a| a.zoom(None)),
        line(),
        Item::role("Toggle Full Screen", Role::FullScreen),
        // The Mac gives the item above its own key, fn and F, and takes away the usual one.
        Item::role("Toggle Full Screen", Role::FullScreen).hidden(),
    ]);

    menu_bar(
        main,
        vec![
            Item::open(
                NAME,
                vec![
                    Item::role(&format!("About {NAME}"), Role::About),
                    act(&format!("Welcome to {NAME}"), "", "welcome", none()),
                    line(),
                    Item::services(),
                    line(),
                    Item::role(&format!("Hide {NAME}"), Role::Hide),
                    Item::role("Hide Others", Role::HideOthers),
                    Item::role("Show All", Role::ShowAll),
                    line(),
                    call(&format!("Quit {NAME}"), QUIT, App::leave),
                ],
            ),
            Item::open(
                "File",
                vec![
                    call("New tab", "cmd+t", |a| a.command(true)),
                    act("New space", "cmd+n", "newSpace", none()),
                    call("Open address", "cmd+l", |a| a.command(false)),
                    act("Reopen closed tab", "shift+cmd+t", "reopen", none()),
                    line(),
                    act("Copy link", "shift+cmd+c", "copyLink", none()),
                    act("Pin or unpin tab", "cmd+d", "pin", none()),
                    line(),
                    call("Close", "cmd+w", App::close_front),
                ],
            ),
            Item::open(
                "Edit",
                vec![
                    Item::role("Undo", Role::Undo),
                    Item::role("Redo", Role::Redo),
                    line(),
                    Item::role("Cut", Role::Cut),
                    Item::role("Copy", Role::Copy),
                    Item::role("Paste", Role::Paste),
                    Item::role("Select All", Role::SelectAll),
                    line(),
                    act("Find in page", "cmd+f", "findOpen", none()),
                ],
            ),
            Item::open("View", view),
            Item::open(
                "Develop",
                vec![
                    call("Developer tools", "alt+cmd+i", crate::app::App::tools_in_front),
                    act("Terminal", "ctrl+`", "pane", json!("term")),
                    act("Connections", "", "pane", json!("net")),
                    act("Comments", "", "pane", json!("notes")),
                    line(),
                    act("New cURL request", "", "curlNew", none()),
                    call("Select UI", "alt+cmd+c", |a| a.start_pick(a.used_page())),
                    line(),
                    act("Show or hide the panel", "cmd+j", "dock", none()),
                    line(),
                    call("AI tools…", "", |a| a.tell("tools", &Value::Null)),
                ],
            ),
            Item::open(
                "Phone",
                vec![
                    act("Phone window", "shift+cmd+m", "device", none()),
                    act("Rotate", "alt+cmd+r", "rotate", none()),
                    act("Home", "", "phoneButton", json!("home")),
                    act("Lock or wake", "", "phoneButton", json!("power")),
                    act("Volume up", "", "phoneButton", json!("up")),
                    act("Volume down", "", "phoneButton", json!("down")),
                    line(),
                    act("More…", "", "phoneMenu", none()),
                ],
            ),
            Item::open("Spaces", spaces),
            Item::open("History", vec![act("Back", "cmd+[", "back", none()), act("Forward", "cmd+]", "forward", none())]),
            Item::open("Window", window),
        ],
    );
}
