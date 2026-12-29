//! Where the app logs in by itself, there is no helper program: the connection asks right here.
use super::raise;
use crate::app::on_app;
use engine::on_main;
use link::Asker;
use std::sync::Arc;

pub struct Desk;

/// When nobody waits for the answer any more, the question goes away.
struct Waiting(u32);

impl Drop for Waiting {
    fn drop(&mut self) {
        let id = self.0;
        on_main(move |_| on_app(|a| a.answer(id, None)));
    }
}

impl Desk {
    pub fn open() -> std::io::Result<Self> {
        Ok(Self)
    }

    /// Shows what the login to this server asks.
    pub fn asker(&self, server: &str) -> Asker {
        let server = server.to_string();
        Asker(Arc::new(move |q| {
            let server = server.clone();
            Box::pin(async move {
                let (id, answered) = raise(server, q.words, q.confirm, false);
                let _waiting = Waiting(id);
                answered.await.ok().flatten()
            })
        }))
    }
}
