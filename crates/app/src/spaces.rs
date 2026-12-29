//! Spaces: as many as you like on this computer, and one for each server.
use crate::{
    app::{Answer, App, HUES, on_app},
    history,
    saved::{HERE, Space, THIS, profile_id},
    screens::NAME,
};
use engine::{Item, Profile, Question};
use serde_json::{Value, json};
use tools::search::{ENGINES, engine};

/// The first colour nobody has yet.
fn free_hue(used: &[f64]) -> f64 {
    HUES.into_iter().find(|h| !used.contains(h)).unwrap_or(HUES[used.len() % HUES.len()])
}

/// A number the way JavaScript writes it with 36 digits.
fn base36(mut n: u64) -> String {
    let mut out = Vec::new();
    while n > 0 || out.is_empty() {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    out.iter().rev().map(|&b| char::from(b)).collect()
}

impl App {
    pub fn enter(&mut self, name: &str) {
        if self.store.now.order.iter().any(|n| n == name) {
            self.space = name.into();
            self.home_rev += 1;
            self.draw_terminal();
            self.push();
            self.refresh(name);
        }
    }

    /// A new space is on this computer. It connects to nothing, and its name is ready to be typed over.
    fn new_space(&mut self) -> String {
        let order = self.store.now.order.clone();
        let taken: Vec<String> = order.iter().map(|n| self.label(n)).collect();
        let n = (2..).find(|n| !taken.contains(&format!("Space {n}"))).unwrap_or(2);
        let hue = free_hue(&order.iter().map(|n| self.look_of(n).0).collect::<Vec<_>>());
        let id = format!("~{}", base36(history::now() as u64));
        self.store.now.spaces.insert(id.clone(), Space { local: Some(true), title: Some(format!("Space {n}")), hue: Some(hue), ..Space::default() });
        self.store.now.order.push(id.clone());
        self.keep();
        self.enter(&id);
        self.draw_now();
        self.window.focus(&self.ui);
        self.tell("look", &json!(id));
        id
    }

    fn set_look(&mut self, d: &Value) {
        let Some(name) = d["name"].as_str().filter(|n| self.store.now.order.iter().any(|o| o == n)) else { return };
        let local = self.is_local(name);
        let look = self.store.now.spaces.entry(name.into()).or_default();
        look.hue = d["hue"].as_f64().or(look.hue);
        look.tone = d["tone"].as_f64().map(|t| t.clamp(0., 1.6)).or(look.tone);
        if let Some(icon) = d["icon"].as_str().filter(|i| i.len() <= 8 && i.bytes().all(|b| b.is_ascii_lowercase())) {
            look.icon = Some(icon.into());
        }
        if let Some(title) = d["title"].as_str().map(str::trim).filter(|t| local && !t.is_empty()) {
            look.title = Some(title.chars().take(40).collect());
        }
        self.extra_looks(name);
        self.push();
    }

    /// Asks first, and then deletes a space with its tabs and its history.
    fn forget(&mut self, name: &str) {
        let open = self.tabs.iter().filter(|t| t.space == name && !t.url.is_empty()).count();
        if name == HERE || !self.store.now.order.iter().any(|n| n == name) {
            return;
        }
        let (local, label) = (self.is_local(name), self.label(name));
        if local && open == 0 {
            return self.forgotten(name);
        }
        let (text, detail) = if local {
            let tabs = if open == 1 { "Its tab".into() } else { format!("Its {open} tabs") };
            (format!("Delete {label}?"), format!("{tabs} and its history are deleted. Your other spaces and your logins stay."))
        } else {
            let out = if self.store.now.exit == name {
                format!(" Websites in your own spaces open through it now. After this they open from {THIS} again.")
            } else {
                String::new()
            };
            (
                format!("Remove {name} from {NAME}?"),
                format!("Its tabs, history and logins in {NAME} are deleted from this computer. Nothing changes on the server.{out}"),
            )
        };
        let buttons = [if local { "Delete" } else { "Remove" }, "Cancel"];
        let name = name.to_string();
        self.question(&Question { text: &text, detail: &detail, buttons: &buttons, usual: 1, escape: 1, warning: true }, move |n| {
            if n == 0 {
                let gone = name.clone();
                on_app(|a| a.when_let_go(Some(&name), move |a| a.forgotten(&gone)));
            }
        });
    }

    fn forgotten(&mut self, name: &str) {
        // You have just been told, so this comes before the server goes.
        if self.store.now.exit == name {
            self.store.now.exit.clear();
            self.reroute();
        }
        self.disconnect(name);
        if !self.is_local(name) {
            self.end_shells(name);
        }
        self.notes.clear_if(|n| n["space"] == name);
        self.servers.shift_remove(name);
        // The logins of your own spaces are shared, so only a server's are deleted.
        if !self.is_local(name) && !self.passing {
            for kind in ["dev", "web"] {
                let id = profile_id(&self.store.now.seed, &format!("{name}-{kind}"));
                Profile::forget(self.main, id, |done| {
                    if let Err(why) = done {
                        eprintln!("The logins of a removed server are still on {THIS}: {why}");
                    }
                });
            }
        }
        self.tabs.retain(|t| t.space != name);
        self.order = None;
        let s = &mut self.store.now;
        s.order.retain(|n| n != name);
        s.spaces.shift_remove(name);
        s.servers.remove(name);
        self.front.remove(name);
        self.history.clear(name);
        self.keep();
        if self.space == name { self.enter(HERE) } else { self.push() }
    }

    fn space_menu(&self, name: &str) -> Vec<Item> {
        let (local, first, label, s) = (self.is_local(name), name == HERE, self.label(name), &self.store.now);
        let mine = || name.to_string();
        let mut search: Vec<Item> = ENGINES
            .iter()
            .map(|e| {
                Item::call(e.name, "", move || {
                    on_app(|a| {
                        a.store.now.engine = e.id.into();
                        a.keep();
                        a.push();
                    });
                })
                .ticked(engine(&s.engine).id == e.id)
            })
            .collect();
        search.extend([
            Item::line(),
            Item::call("Suggest as I type", "", || {
                on_app(|a| {
                    a.store.now.suggest = !a.store.now.suggest;
                    a.keep();
                });
            })
            .ticked(s.suggest),
        ]);
        let look = mine();
        let mut items = vec![
            Item::call(if local { "Change name, colour and icon" } else { "Change colour and icon" }, "", move || on_app(|a| a.tell("look", &json!(look)))),
            Item::open("Search with", search),
        ];
        if local {
            items.push(Item::open("Open websites from", self.exit_menu()));
        }
        let clear = mine();
        items.extend([
            Item::line(),
            Item::call(&format!("Clear history in {label}"), "", move || {
                on_app(|a| {
                    a.history.clear(&clear);
                    a.home_rev += 1;
                    a.push();
                    a.toast("History cleared", None);
                });
            }),
        ]);
        if !local {
            let (server, there) = (mine(), self.status_of(name));
            items.push(Item::line());
            items.push(if there == "idle" || there == "failed" {
                Item::call("Connect", "", move || on_app(|a| a.chosen("connect", &json!(server))))
            } else {
                Item::call("Disconnect", "", move || on_app(|a| a.chosen("disconnect", &json!(server))))
            });
        }
        if !first {
            let gone = mine();
            if local {
                items.push(Item::line());
            }
            items.push(Item::call(if local { "Delete this space…" } else { "Remove this space…" }, "", move || on_app(|a| a.forget(&gone))));
        }
        items
    }

    fn exit_menu(&self) -> Vec<Item> {
        let pick = |label: &str, name: String| {
            let ticked = self.store.now.exit == name;
            Item::call(label, "", move || on_app(|a| a.chosen("exit", &json!(name)))).ticked(ticked)
        };
        let mut items = vec![pick(HERE, String::new())];
        let servers = self.server_names();
        if servers.is_empty() {
            items.extend([Item::line(), Item::call("Add a server…", "", || on_app(|a| a.tell("servers", &Value::Null)))]);
        } else {
            items.extend(servers.into_iter().map(|n| pick(&n.clone(), n)));
        }
        items
    }

    pub fn act_on_space(&mut self, kind: &str, d: &Value) -> Option<Result<Answer, String>> {
        let name = d.as_str().unwrap_or_default();
        match kind {
            "newSpace" => return Some(Ok(Some(json!(self.new_space())))),
            "setLook" => self.set_look(d),
            "forget" => self.forget(name),
            "spaceMenu" if self.store.now.order.iter().any(|n| n == name) => self.pop(self.space_menu(name)),
            "exitMenu" => self.pop(self.exit_menu()),
            _ => return self.act_on_server(kind, d),
        }
        Some(Ok(None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_names_and_colours_like_the_original() {
        assert_eq!((base36(0), base36(1_790_000_000_000)), ("0".into(), "mubbs7i8".into()));
        assert_eq!((free_hue(&[240.]), free_hue(&[240., 172.]), free_hue(&HUES)), (172., 75., 172.));
    }
}
