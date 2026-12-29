//! The smallest useful add-on. The tests start the app with it, and docs/add-ons.md explains each part.
//! Try it: ./dev run -p app --example sample
use app::{About, AddOn, Answer, Browser, Button, File, Files, Machine};
use serde_json::{Value, json};
use std::{borrow::Cow, collections::HashMap, rc::Rc, sync::Arc};

#[derive(Default)]
struct Page {
    unsaved: usize,
    full: bool,
    pressed: Vec<String>,
}

#[derive(Default)]
struct Sample(HashMap<String, Page>);

impl AddOn for Sample {
    fn about(&self) -> About {
        let button = |id: &str, name: &str| Button { id: id.into(), name: name.into(), picture: "app://sample/dot.svg".into() };
        About { host: "sample", name: "Sample".into(), keys: "shift+cmd+d", hint: "⇧⌘D".into(), start: vec![button("one", "One"), button("two", "Two")] }
    }

    fn files(&self) -> Files {
        Rc::new(|path| {
            let (kind, bytes): (_, &'static [u8]) = match path {
                "index.html" => ("text/html", include_bytes!("sample/index.html")),
                "page.js" => ("text/javascript", include_bytes!("sample/page.js")),
                "dot.svg" => ("image/svg+xml", include_bytes!("sample/dot.svg")),
                _ => return None,
            };
            Some(File { kind, bytes: Cow::Borrowed(bytes) })
        })
    }

    fn opened(&mut self, _: &mut Browser, server: &str) {
        self.0.insert(server.into(), Page::default());
    }

    fn heard(&mut self, app: &mut Browser, server: &str, what: &str, data: &Value, answer: Answer) {
        let Some(page) = self.0.get_mut(server) else { return };
        match what {
            "about" => answer.send(&json!({ "server": server, "pressed": page.pressed, "visits": app.kept(server) })),
            "unsaved" => {
                page.unsaved = data.as_u64().unwrap_or(0) as usize;
                answer.send(&Value::Null);
            }
            "full" => {
                page.full = *data == true;
                app.changed();
                answer.send(&Value::Null);
            }
            "leave" => app.leave(server),
            // A command on the server, over the connection that is already there.
            "name" => {
                let machine: Option<Arc<dyn Machine>> = app.machine(server);
                app.after(answer, async move {
                    let out = machine.ok_or("not connected")?.run("uname -s", None, 200).await.map_err(|e| e.words)?;
                    Ok(json!(String::from_utf8_lossy(&out.out).trim()))
                });
            }
            _ => answer.refuse("not known"),
        }
    }

    fn pressed(&mut self, app: &mut Browser, server: &str, button: &str) {
        if let Some(page) = self.0.get_mut(server) {
            page.pressed.push(button.into());
        }
        let visits = app.kept(server).and_then(Value::as_u64).unwrap_or(0);
        app.keep(server, json!(visits + 1));
        app.tell(server, "pressed", &json!(button));
        // From another thread it would be the same.
        app.post(server).send("later", json!(button));
    }

    fn came(&mut self, app: &mut Browser, server: &str, what: &str, data: &Value) {
        app.tell(server, what, data);
    }

    fn closed(&mut self, server: &str) {
        self.0.remove(server);
    }

    fn full(&self, server: &str) -> bool {
        self.0.get(server).is_some_and(|p| p.full)
    }

    fn unsaved(&self, server: &str) -> usize {
        self.0.get(server).map_or(0, |p| p.unsaved)
    }
}

fn main() {
    app::run(Some(Box::new(Sample::default())));
}
