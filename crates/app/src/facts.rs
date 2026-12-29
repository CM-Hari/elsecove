//! What a machine says about itself: the apps that run there, how busy it is, and the line on the start page.
use crate::{
    app::{App, on_app},
    history,
    saved::HERE,
    server::WORK,
};
use base::machine::Machine;
use engine::{later, on_main};
use facts::{
    apps::{self, list_apps},
    beats::Beats,
    health::{Health, health, own_health},
    pulse::{Now, watch, watch_own},
};
use link::ThisComputer;
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::task::JoinHandle;

const TURN: Duration = Duration::from_secs(4);

/// What is known about one machine. All your own spaces share one.
#[derive(Default)]
pub struct Known {
    pub apps: Option<Vec<apps::App>>,
    pub apps_error: String,
    pub health: Option<Health>,
    pub beats: Beats,
    busy: bool,
    checked: Option<Instant>,
    eye: Option<Eye>,
    eyes: u32,
    /// After a reading broke off, it is not tried again before this.
    blind: Option<Instant>,
}

/// Goes on reading until it is dropped.
struct Eye(JoinHandle<()>);

impl Drop for Eye {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Known {
    /// A look at the apps is under way.
    pub fn looking(&self) -> bool {
        self.busy
    }

    pub fn likely(&self) -> Option<usize> {
        self.apps.as_ref().map(|all| all.iter().filter(|a| a.likely).count())
    }

    /// What counts as news. How much an app holds and how old it is changes all the time.
    fn brief(&self) -> String {
        let apps: Option<Vec<_>> = self.apps.as_ref().map(|all| all.iter().map(|a| json!([a.port, a.pid, a.name, a.folder, a.path, a.likely])).collect());
        let health = self.health.as_ref().map(|h| json!([h.cores, h.memory, h.disk, h.os]));
        json!([apps, self.apps_error, health]).to_string()
    }
}

/// When the next look at the apps is due. Without news it looks less often.
#[derive(Default)]
pub struct Rhythm {
    same: u32,
    due: Option<Instant>,
}

impl App {
    /// The machine of a space.
    pub fn machine_of(&self, space: &str) -> String {
        if self.is_local(space) { HERE.into() } else { space.into() }
    }

    pub fn known(&self, space: &str) -> Option<&Known> {
        self.known.get(&self.machine_of(space))
    }

    pub fn reach(&self, machine: &str) -> Option<Arc<dyn Machine>> {
        if machine == HERE {
            return Some(Arc::new(ThisComputer::default()));
        }
        let s = self.servers.get(machine).filter(|s| s.status == "up")?;
        Some(s.link.clone()?)
    }

    /// Looks again at what runs on the machine of this space.
    pub fn refresh(&mut self, space: &str) {
        let name = self.machine_of(space);
        let Some(machine) = self.reach(&name) else { return };
        let k = self.known.entry(name.clone()).or_default();
        if std::mem::replace(&mut k.busy, true) {
            return;
        }
        let check = k.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(11));
        if check {
            k.checked = Some(Instant::now());
        }
        WORK.spawn(async move {
            #[cfg(windows)]
            let apps = if name == HERE { Ok(facts::own_apps(&engine::sockets())) } else { list_apps(&*machine).await };
            #[cfg(not(windows))]
            let apps = list_apps(&*machine).await;
            let new = match check {
                true if name == HERE => own_health().await.ok(),
                true => health(&*machine).await,
                false => None,
            };
            on_main(move |_| on_app(|a| a.learned(&name, apps.map_err(|e| e.words), new)));
        });
    }

    fn learned(&mut self, name: &str, apps: Result<Vec<apps::App>, String>, health: Option<Health>) {
        // Disconnected in the meantime.
        if self.reach(name).is_none() {
            self.known.remove(name);
            return;
        }
        let k = self.known.entry(name.into()).or_default();
        let before = k.brief();
        k.busy = false;
        match apps {
            Ok(apps) => (k.apps, k.apps_error) = (Some(apps), String::new()),
            Err(why) => k.apps_error = why,
        }
        let looked = health.is_some();
        if looked {
            k.health = health;
        }
        let news = k.brief() != before;
        if self.machine_of(&self.space) == name {
            self.rhythm.same = if news { 0 } else { self.rhythm.same + 1 };
        }
        if news {
            self.home_rev += 1;
        }
        if news || looked {
            self.push();
        }
    }

    /// Every few seconds, while a start page is in front of you.
    pub fn keep_looking() {
        later(TURN, |_| {
            on_app(App::look_around);
            Self::keep_looking();
        });
    }

    fn look_around(&mut self) {
        if !self.at_home() {
            self.rhythm = Rhythm::default();
            return;
        }
        if self.rhythm.due.is_some_and(|t| Instant::now() < t) {
            return;
        }
        let wait = if self.rhythm.same < 10 { 3900 } else { 14000 };
        self.rhythm.due = Some(Instant::now() + Duration::from_millis(wait));
        if self.is_local(&self.space) {
            let old = |a: &Self, n: &str| a.known.get(n).and_then(|k| k.checked).is_none_or(|t| t.elapsed() > Duration::from_secs(15));
            for name in self.servers.keys().filter(|n| old(self, n)).cloned().collect::<Vec<_>>() {
                self.refresh(&name);
            }
        }
        let space = self.space.clone();
        self.refresh(&space);
    }

    /// You are looking at a start page.
    fn at_home(&self) -> bool {
        self.current().is_none() && !self.on_extra() && (self.passing || self.window.active())
    }

    /// Reads what the machine is doing for as long as you look at its start page.
    pub fn watch_machine(&mut self) {
        let on = (self.current().is_none() && !self.on_extra() && (self.passing || self.window.visible())).then(|| self.machine_of(&self.space));
        for (_, k) in self.known.iter_mut().filter(|(n, _)| Some(*n) != on.as_ref()) {
            k.eye = None;
        }
        let Some((name, machine)) = on.and_then(|n| Some((n.clone(), self.reach(&n)?))) else { return };
        let k = self.known.entry(name.clone()).or_default();
        if k.eye.is_some() || k.blind.is_some_and(|t| Instant::now() < t) {
            return;
        }
        k.eyes += 1;
        let (turn, at) = (k.eyes, name.clone());
        let tell = move |now: Now| {
            let name = at.clone();
            on_main(move |_| on_app(|a| a.beat(&name, turn, &now)));
        };
        k.eye = Some(Eye(WORK.spawn(async move {
            let watching = if name == HERE { Ok(watch_own(3, tell)) } else { watch(&*machine, 2, tell).await };
            if let Ok(mut w) = watching {
                w.ended().await;
            }
            on_main(move |_| {
                on_app(|a| {
                    if let Some(k) = a.known.get_mut(&name).filter(|k| k.eyes == turn) {
                        k.eye = None;
                        k.blind = Some(Instant::now() + Duration::from_secs(10));
                    }
                });
            });
        })));
    }

    fn beat(&mut self, name: &str, turn: u32, now: &Now) {
        let mine = self.machine_of(&self.space) == name;
        let Some(k) = self.known.get_mut(name).filter(|k| k.eyes == turn && k.eye.is_some()) else { return };
        k.beats.add(history::now(), now);
        let latest = json!(k.beats.latest());
        if mine {
            self.tell("pulse", &latest);
        }
    }

    /// The apps for the command bar: those that fit the words and are not open yet.
    pub fn running(&self, words: &[String], open: &[u16]) -> Vec<Value> {
        let fits =
            |a: &&apps::App| words.iter().all(|w| [a.port.to_string(), a.folder.to_lowercase(), a.name.to_lowercase()].iter().any(|f| f.contains(w.as_str())));
        let all = self.known(&self.space).and_then(|k| k.apps.as_deref()).unwrap_or_default();
        let not_open = |a: &&apps::App| a.port().is_none_or(|p| !open.contains(&p));
        let title = |a: &apps::App| if a.folder.is_empty() { a.name.clone() } else { a.folder.clone() };
        all.iter().filter(|a| a.likely).filter(not_open).filter(fits).take(4).map(|a| json!({ "port": a.port(), "title": title(a) })).collect()
    }
}
