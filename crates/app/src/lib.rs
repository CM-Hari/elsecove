//! The app. `run` starts it, with an add-on or without one.
// What only the tests call is left out of a finished app, so there it counts as unused.
#![cfg_attr(not(debug_assertions), allow(dead_code))]

mod addon;
mod ai;
mod app;
mod curl;
mod facts;
mod film;
mod history;
mod menu;
mod notes;
mod own;
mod pages;
mod phone;
mod pick;
mod private;
mod question;
mod reach;
mod requests;
mod saved;
mod screens;
mod seal;
mod server;
mod shell;
mod spaces;
mod terminal;
mod tidy;

pub use addon::{About, AddOn, Answer, Browser, Button, Post, Work};
use app::App;
pub use base::machine::{Machine, Output, Running, Wire};
pub use engine::{File, Files};
pub use pages::from_away;
pub use shell::{Said, Shell};
use std::path::PathBuf;
#[cfg(debug_assertions)]
use {
    app::with,
    engine::{later, quit},
    serde_json::Value,
    std::{
        cell::Cell,
        rc::Rc,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering::SeqCst},
        },
        time::Duration,
    },
};

/// The name of an environment variable that is this app's own.
pub fn own_key(name: &str) -> String {
    format!("{}_{name}", env!("PRODUCT_ID").to_uppercase().replace(|c: char| !c.is_ascii_alphanumeric(), "_"))
}

/// The folder for settings.
fn usual_folder() -> PathBuf {
    #[cfg(windows)]
    if let Some(all) = std::env::var_os("APPDATA") {
        return PathBuf::from(all).join(env!("PRODUCT_APP_ID"));
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let all = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"))
    };
    all.join(env!("PRODUCT_APP_ID"))
}

/// Runs the app until it ends. An add-on is part of the program that calls this; docs/add-ons.md shows how to write one.
pub fn run(add_on: Option<Box<dyn AddOn>>) {
    #[cfg(unix)]
    if let Some(code) = question::helper() {
        std::process::exit(code);
    }
    if let Some(code) = ai::connector::run(|| std::env::var_os(own_key("SOCK")).map_or_else(|| usual_folder().join("ai.sock"), PathBuf::from)) {
        std::process::exit(code);
    }
    #[cfg(not(target_os = "macos"))]
    engine::named(env!("PRODUCT_APP_ID"), screens::NAME);
    // Everything on the main thread may start work that waits.
    let _in = server::WORK.enter();
    #[cfg(debug_assertions)]
    let arg = |name: &str| std::env::args().skip_while(|a| a != name).nth(1);
    #[cfg(debug_assertions)]
    let (picture, steps) = (arg("--picture"), arg("--do").and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok()).unwrap_or_default());
    #[cfg(not(debug_assertions))]
    let picture: Option<String> = None;
    // The Mac starts an app only once by itself. A test with a folder of its own may run beside yours.
    #[cfg(not(target_os = "macos"))]
    if std::env::var_os(own_key("DATA")).is_none() && !engine::first(env!("PRODUCT_APP_ID"), || app::on_app(|a| a.bring(None))) {
        return;
    }
    engine::run(picture.is_some(), move |main| {
        for call in engine::missing() {
            eprintln!("This version of {} lacks {call}", saved::SYSTEM);
        }
        // A test gives its own folder, so that it never touches yours.
        let folder = std::env::var_os(own_key("DATA")).map(PathBuf::from);
        App::start(main, folder.as_ref().unwrap_or(&usual_folder()), folder.is_none(), picture.is_none(), add_on);
        #[cfg(debug_assertions)]
        if let Some(to) = picture {
            when_ready(400, move || rehearse(steps, to));
        }
    });
}

/// For tests: waits until the screens have loaded, which takes a slow computer several seconds.
#[cfg(debug_assertions)]
fn when_ready(tries: u32, then: impl FnOnce() + Send + 'static) {
    if tries == 0 || with(|a| a.ready) == Some(true) {
        return then();
    }
    later(Duration::from_millis(50), move |_| when_ready(tries - 1, then));
}

/// For tests: asks again and again until the answer is true, for at most 15 seconds.
#[cfg(debug_assertions)]
fn until(step: Value, tries: u32, seen: Arc<AtomicBool>, steps: Vec<Value>, to: String) {
    if seen.load(SeqCst) || tries == 0 {
        if tries == 0 {
            println!("gave up waiting: {step}");
        }
        return rehearse(steps, to);
    }
    let yes = seen.clone();
    with(|a| {
        if let Some(view) = a.view_for_test(step[1].as_str().unwrap_or_default()) {
            view.ask(step[2].as_str().unwrap_or_default(), move |r| {
                if r.is_ok_and(|r| r == "true") {
                    yes.store(true, SeqCst);
                }
            });
        }
    });
    later(Duration::from_millis(100), move |_| until(step, tries - 1, seen, steps, to));
}

/// For tests: does a list of actions out of sight, saves pictures of the result and prints the state. A finished app does not have it.
#[cfg(debug_assertions)]
fn rehearse(mut steps: Vec<Value>, to: String) {
    // A step can say how long to wait before it: ["wait", 2000].
    let wait = if steps.first().is_some_and(|s| s[0] == "wait") { steps.remove(0)[1].as_u64().unwrap_or(0) } else { 700 };
    later(Duration::from_millis(wait), move |_| {
        if !steps.is_empty() {
            let step = steps.remove(0);
            if step[0] == "ask" {
                with(|a| a.ask(step[1].as_str().unwrap_or_default()));
                return rehearse(steps, to);
            }
            // Goes on when this is true in "ui", "page" or "phone", however slow the computer is: ["until", "page", script].
            if step[0] == "until" {
                return until(step, 150, Arc::default(), steps, to);
            }
            if step[0] == "state" {
                with(|a| {
                    let s = a.state();
                    println!(
                        "state: {} ask:{} here:{} route:{} {}",
                        s["space"],
                        s["ask"],
                        s["here"]["error"],
                        s["here"]["route"]["text"],
                        s["spaces"].as_array().into_iter().flatten().map(|v| format!("{}={} ", v["label"], v["status"])).collect::<String>()
                    );
                    for t in s["tabs"].as_array().into_iter().flatten() {
                        let icon = t["icon"].as_str().unwrap_or_default();
                        println!(
                            "  {}{} {} {} icon:{} find:{} notice:{} error:{} going:{}",
                            if t["id"] == s["active"] { "*" } else { " " },
                            t["id"],
                            t["title"],
                            t["url"],
                            &icon[..icon.len().min(24)],
                            t["find"],
                            t["notice"],
                            t["error"],
                            t["going"]
                        );
                    }
                });
                return rehearse(steps, to);
            }
            if step[0] == "windows" {
                with(|a| println!("windows: {:?}", engine::Window::on_screen(a.main)));
                return rehearse(steps, to);
            }
            if step[0] == "red-button" {
                with(|a| a.press_red());
                return rehearse(steps, to);
            }
            if step[0] == "processes" {
                with(|a| println!("processes: {} {:?}", std::process::id(), a.processes()));
                return rehearse(steps, to);
            }
            // Pictures in between: ["shot", "name"].
            if step[0] == "shot" {
                let here = format!("{to}-{}", step[1].as_str().unwrap_or_default());
                with(|a| {
                    a.pictures(move |what, png| {
                        if let Some(png) = png {
                            let _ = std::fs::write(format!("{here}.{what}.png"), png);
                        }
                    });
                });
                return rehearse(steps, to.clone());
            }
            // As when the network goes away. It ends only what this app started.
            if step[0] == "kill-ssh" {
                let me = std::process::id().to_string();
                let _ = std::process::Command::new("/usr/bin/pkill").args(["-KILL", "-P", &me, "-x", "ssh"]).status();
                return rehearse(steps, to);
            }
            if step[0] == "page" {
                with(|a| a.ask_page(step[1].as_str().unwrap_or_default()));
                return rehearse(steps, to);
            }
            // Which button a test takes when it is asked something: ["choose", 1].
            if step[0] == "choose" {
                with(|a| a.choice = step[1].as_u64().unwrap_or(0) as usize);
                return rehearse(steps, to);
            }
            // A letter with the command key, in the page or the add-on: ["shortcut", "l"].
            if step[0] == "shortcut" {
                with(|a| a.shortcut(step[1].as_str().unwrap_or_default()));
                return rehearse(steps, to);
            }
            if step[0] == "add-on" {
                with(|a| a.ask_extra(step[1].as_str().unwrap_or_default()));
                return rehearse(steps, to);
            }
            // As when the window is closed.
            if step[0] == "leave" {
                with(App::leave);
                return rehearse(steps, to);
            }
            if step[0] == "tools" {
                with(|a| a.ask_tools(step[1].as_str().unwrap_or_default()));
                return rehearse(steps, to);
            }
            // ["mouse", [x, y, true]] goes there and presses the button, with "phone" at the end in the phone's window. ["glass"] saves what is drawn over the page.
            if step[0] == "mouse" {
                let at = |i: usize| step[1][i].as_f64().unwrap_or(0.);
                with(|a| a.mouse(at(0), at(1), step[1][2] == true, step[2] == "phone"));
                return rehearse(steps, to);
            }
            // The phone's own menu, by the words in it.
            if step[0] == "choice" {
                with(|a| a.pick_on_phone(step[1] == "tools"));
                return rehearse(steps, to);
            }
            if step[0] == "glass" {
                if let Some(png) = with(|a| a.glass()).flatten() {
                    let _ = std::fs::write(format!("{to}.glass.png"), png);
                }
                return rehearse(steps, to);
            }
            if step[0] == "term" {
                with(|a| a.ask_terminal(step[1].as_str().unwrap_or_default()));
                return rehearse(steps, to);
            }
            // The drawing of the phone, the page in it, and a picture of both: ["phone", script], ["site", script], ["shoot", name, "body" | "page" | "all"].
            if step[0] == "phone" || step[0] == "site" {
                with(|a| a.ask_phone(step[0] == "site", step[1].as_str().unwrap_or_default()));
                return rehearse(steps, to);
            }
            // A finger on the phone's page, or on the drawing with "frame" at the end: ["touch", [[x, y, ms], …], "frame"].
            if step[0] == "touch" {
                let path = step[1].as_array().cloned().unwrap_or_default();
                with(|a| a.touch_phone(&path, step[2] == "frame"));
                return rehearse(steps, to);
            }
            if step[0] == "shoot" {
                let how = ["page", "all"].into_iter().find(|h| step[2] == *h).unwrap_or("body");
                with(|a| a.picture_phone(how, format!("{to}.{}.png", step[1].as_str().unwrap_or("phone"))));
                return rehearse(steps, to);
            }
            println!("{step} -> {:?}", with(|a| a.act(step[0].as_str().unwrap_or_default(), &step[1])));
            return rehearse(steps, to);
        }
        let left = Rc::new(Cell::new(5));
        let done = move |what: &'static str, png: Option<Vec<u8>>| {
            if let Some(png) = png {
                let _ = std::fs::write(format!("{to}.{what}.png"), png);
            }
            left.set(left.get() - 1);
            if left.get() == 0 {
                println!("{}", with(|a| a.state()).unwrap_or_default());
                later(Duration::ZERO, quit);
            }
        };
        with(|a| a.pictures(done));
    });
}
