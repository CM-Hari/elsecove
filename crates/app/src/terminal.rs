//! The terminal: shells on this computer, or on a server over the login the app already has.
//! Only the terminal's own page can type into a shell or read from it. The rest of the interface can open and close the pane, websites cannot reach it at all.
use crate::{
    app::{App, How, with},
    saved::HERE,
    screens,
    shell::{Said, Shell},
};
use engine::{Layer, Own, Reply, View, on_main, soon};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

const MOST: usize = 12;

struct Tab {
    id: String,
    place: String,
    /// Where its links open.
    space: String,
    title: String,
    ended: bool,
    run: Shell,
    born: Instant,
}

pub struct Terminal {
    pub view: Option<View>,
    ready: bool,
    /// A shell was asked for before the page was there.
    wanted: bool,
    shells: Vec<Tab>,
    front: HashMap<String, String>,
    size: (u16, u16),
    count: u64,
}

impl Default for Terminal {
    fn default() -> Self {
        Self { view: None, ready: false, wanted: false, shells: Vec::new(), front: HashMap::new(), size: (80, 24), count: 0 }
    }
}

impl Terminal {
    fn send(&self, message: &[Value]) {
        if let Some(view) = self.view.as_ref().filter(|_| self.ready) {
            let list: Vec<String> = message.iter().map(Value::to_string).collect();
            view.script(&format!("hear({})", list.join(",")));
        }
    }

    fn at(&self, id: &str) -> Option<usize> {
        self.shells.iter().position(|s| s.id == id)
    }

    /// The end of the app: a shell must not live on without its window.
    pub fn stop(&mut self) {
        for s in self.shells.iter_mut().filter(|s| !s.ended) {
            s.run.end();
        }
    }
}

/// A name a program gives its window: short, and without characters you cannot see.
fn title(text: &str) -> String {
    static HIDDEN: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"[\p{C}\p{Default_Ignorable_Code_Point}]").expect("a fixed pattern"));
    cut(&HIDDEN.replace_all(cut(text, 200), ""), 40).to_string()
}

/// At most this many UTF-16 units, like `slice` in JavaScript, but never half a character.
fn cut(text: &str, most: usize) -> &str {
    let mut used = 0;
    let end = text.char_indices().find(|(_, c)| {
        used += c.len_utf16();
        used > most
    });
    end.map_or(text, |(i, _)| &text[..i])
}

impl App {
    /// The machine you see. All spaces of this computer share one, so they also share their shells.
    fn place(&self) -> String {
        if self.is_local(&self.space) { HERE.into() } else { self.space.clone() }
    }

    fn make_terminal(&mut self) {
        if self.shells.view.is_some() {
            return;
        }
        let own = Own {
            host: "term",
            script: Cow::Borrowed(include_str!("shell.js")),
            files: Rc::new(|path| screens::file("term", path)),
            beside: None,
            frame: None,
            heard: Rc::new(|text, reply: Reply| {
                reply.send("");
                if let Ok(Value::Array(m)) = serde_json::from_str(&text) {
                    with(|a| a.terminal_says(&m));
                }
            }),
        };
        let view = View::own(self.main, own);
        view.round(10.);
        #[cfg(not(target_os = "macos"))]
        view.keeps_keys();
        view.awake(self.passing);
        self.window.add(&view);
        view.hide(true);
        self.order = None;
        self.shells.view = Some(view);
    }

    /// Opening the pane starts a shell when that machine has none. A pane that was open last time waits for you instead.
    pub fn show_terminal(&mut self, wait: bool, fresh: bool) {
        self.make_terminal();
        self.draw_terminal();
        if wait {
            return;
        }
        let place = self.place();
        if fresh || !self.shells.shells.iter().any(|s| s.place == place) {
            self.start_shell();
        }
        soon(self.main, |_| {
            with(|a| {
                if let Some(view) = &a.shells.view {
                    a.window.focus(view);
                    a.shells.send(&[json!("focus")]);
                }
            });
        });
    }

    pub fn draw_terminal(&mut self) {
        let place = self.place();
        let mine: Vec<&Tab> = self.shells.shells.iter().filter(|s| s.place == place).collect();
        let front = self.shells.front.get(&place).filter(|f| mine.iter().any(|s| s.id == **f)).cloned().or_else(|| mine.last().map(|s| s.id.clone()));
        let look = self.look_of(&self.space);
        let state = json!({
            "place": place, "up": self.status_of(&self.space) == "up", "hue": look.0, "tone": look.1, "icon": look.2, "front": front,
            "shells": mine.iter().map(|s| json!({ "id": s.id, "title": s.title, "ended": s.ended })).collect::<Vec<_>>(),
        });
        self.shells.send(&[json!("state"), state]);
        match front {
            Some(f) => self.shells.front.insert(place, f),
            None => self.shells.front.remove(&place),
        };
    }

    fn start_shell(&mut self) {
        if self.status_of(&self.space) != "up" {
            return;
        }
        if self.shells.shells.len() >= MOST {
            return self.toast(&format!("{MOST} shells are open already. Close one first."), None);
        }
        self.make_terminal();
        if !self.shells.ready {
            self.shells.wanted = true;
            return;
        }
        if let Err(why) = self.launch() {
            self.toast(&format!("The terminal could not start ({why})."), None);
        }
    }

    fn launch(&mut self) -> Result<(), String> {
        let link = self.servers.get(&self.space).and_then(|s| s.link.clone());
        self.shells.count += 1;
        let (id, from) = (format!("shell-{}", self.shells.count), format!("shell-{}", self.shells.count));
        // What it says is heard after this turn of the main thread, so the page knows the shell by then.
        let run = Shell::start(link.as_ref(), self.shells.size, move |said| {
            let id = from.clone();
            on_main(move |_| {
                with(|a| match said {
                    Said::Text(text) => a.shells.send(&[json!("data"), json!(id), json!(text)]),
                    Said::End { code, cut } => a.shell_ended(&id, code, cut),
                });
            });
        })?;
        self.shells.send(&[json!("new"), json!(id)]);
        let (space, place) = (self.space.clone(), self.place());
        self.shells.front.insert(place.clone(), id.clone());
        self.shells.shells.push(Tab { id, place, space, title: run.name.clone(), ended: false, run, born: Instant::now() });
        self.draw_terminal();
        self.push();
        Ok(())
    }

    fn shell_ended(&mut self, id: &str, code: u32, cut: bool) {
        let Some(i) = self.shells.at(id) else { return };
        let s = &mut self.shells.shells[i];
        s.ended = true;
        // "exit" closes it, whatever the last command returned. A shell that was cut off, or never got going, stays so that you can read why.
        if cut || (s.place != HERE && code == 255) || (code != 0 && s.born.elapsed() < Duration::from_millis(1500)) {
            self.draw_terminal();
            return self.push();
        }
        self.end_shell(id);
    }

    /// All shells of a machine that is not there any more.
    pub fn end_shells(&mut self, place: &str) {
        for id in self.shells.shells.iter().filter(|s| s.place == place).map(|s| s.id.clone()).collect::<Vec<_>>() {
            self.end_shell(&id);
        }
    }

    fn end_shell(&mut self, id: &str) {
        let Some(i) = self.shells.at(id) else { return };
        let mut s = self.shells.shells.remove(i);
        if !s.ended {
            s.run.end();
        }
        self.shells.send(&[json!("gone"), json!(id)]);
        self.draw_terminal();
        self.push();
    }

    fn terminal_says(&mut self, m: &[Value]) {
        let text = |i: usize| m.get(i).and_then(Value::as_str);
        match text(0).unwrap_or_default() {
            "ready" => {
                self.shells.ready = true;
                self.draw_terminal();
                if std::mem::take(&mut self.shells.wanted) {
                    self.start_shell();
                }
                return;
            }
            "start" => return self.start_shell(),
            "trouble" => return eprintln!("The terminal's page reports: {}", text(1).unwrap_or_default()),
            _ => {}
        }
        let Some(i) = text(1).and_then(|id| self.shells.at(id)) else { return };
        let id = self.shells.shells[i].id.clone();
        let s = &mut self.shells.shells[i];
        match text(0).unwrap_or_default() {
            "type" if !s.ended => {
                if let Some(t) = text(2) {
                    s.run.type_in(t);
                }
            }
            "seen" => s.run.seen(m.get(2).and_then(Value::as_u64).unwrap_or(0) as usize),
            "size" => {
                let n = |i: usize| m.get(i).and_then(Value::as_u64).filter(|n| (2..1000).contains(n)).map(|n| n as u16);
                if let (Some(cols), Some(rows)) = (n(2), n(3)) {
                    if !s.ended {
                        s.run.resize(cols, rows);
                    }
                    self.shells.size = (cols, rows);
                }
            }
            "front" => {
                self.shells.front.insert(s.place.clone(), id);
                self.draw_terminal();
            }
            "title" => {
                let t = title(text(2).unwrap_or_default());
                if !t.is_empty() && t != s.title {
                    s.title = t;
                    self.draw_terminal();
                }
            }
            "close" => self.end_shell(&id),
            "again" => {
                self.end_shell(&id);
                self.start_shell();
            }
            "link" => {
                let space = s.space.clone();
                if let Some(url) = text(2).and_then(|u| url::Url::parse(u).ok()).filter(|u| matches!(u.scheme(), "http" | "https")) {
                    let url = url.as_str().replacen("//0.0.0.0", "//localhost", 1).replacen("//[::]", "//localhost", 1);
                    self.open(&url, How { fresh: true, space: Some(space), ..How::default() });
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_short_and_visible() {
        assert_eq!(title("vi\u{202e}m\u{7} \u{200b}notes"), "vim notes");
        assert_eq!(title(&"😀".repeat(200)).encode_utf16().count(), 40);
    }
}
