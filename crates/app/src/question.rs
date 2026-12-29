//! What ssh asks while it logs in (password, passphrase, code, new host key), shown in the app.
#[cfg(windows)]
mod direct;
#[cfg(unix)]
mod helper;

use crate::app::{App, on_app};
#[cfg(windows)]
pub use direct::Desk;
use engine::on_main;
#[cfg(unix)]
pub use helper::{Desk, helper};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use tokio::sync::oneshot;

/// A question that waits for the person.
pub struct Asked {
    pub id: u32,
    busy: bool,
    server: String,
    prompt: String,
    confirm: bool,
    notice: bool,
    answer: oneshot::Sender<Option<String>>,
}

impl Asked {
    pub fn state(&self) -> Value {
        json!({ "id": self.id, "busy": self.busy, "server": self.server, "prompt": self.prompt, "confirm": self.confirm, "notice": self.notice })
    }
}

static NEXT: AtomicU32 = AtomicU32::new(1);

/// Shows a question, and gives its number and where the answer comes.
fn raise(server: String, prompt: String, confirm: bool, notice: bool) -> (u32, oneshot::Receiver<Option<String>>) {
    let ((answer, answered), id) = (oneshot::channel(), NEXT.fetch_add(1, Relaxed));
    on_main(move |_| on_app(|a| a.asked(Asked { id, busy: false, server, prompt, confirm, notice, answer })));
    (id, answered)
}

impl App {
    fn asked(&mut self, mut q: Asked) {
        // A question that comes up while you type into a page must not catch your words.
        q.busy = !self.raised && engine::last_key().is_some_and(|t| t.elapsed().as_secs() < 3);
        self.asks.push(q);
        self.push();
        self.window.focus(&self.ui);
    }

    pub fn answer(&mut self, id: u32, text: Option<String>) {
        if let Some(i) = self.asks.iter().position(|q| q.id == id) {
            let _ = self.asks.remove(i).answer.send(text);
            self.push();
        }
    }
}
