//! The film of the welcome plays over the whole screen, in front of what is on it. The app's own window waits until the film has drawn a dark one in its place, and then takes over from it.
use crate::{
    app::{App, on_app},
    screens,
};
use engine::{Happened, Main, Own, Place, Reply, View, Window, later, soon};
use serde_json::{Value, json};
use std::{borrow::Cow, rc::Rc, time::Duration};

/// Should its page not work, the app's window still has to come.
const LONGEST: Duration = Duration::from_secs(20);

pub struct Film {
    id: u32,
    window: Window,
    pub view: View,
    /// It has ended, and only covers the app's window until that has drawn itself.
    over: bool,
}

/// Only on the Mac so far. Elsewhere the film plays in the app's window.
#[cfg(target_os = "macos")]
fn veil(main: Main, heard: Rc<dyn Fn(Happened)>, on: &Window) -> Option<Window> {
    Some(Window::veil(main, screens::NAME, heard, on))
}

#[cfg(not(target_os = "macos"))]
fn veil(_: Main, _: Rc<dyn Fn(Happened)>, _: &Window) -> Option<Window> {
    None
}

impl App {
    /// Starts the film, and says whether it could.
    pub fn play(&mut self) -> bool {
        if self.film.is_some() || self.full {
            return self.film.is_some();
        }
        let (main, id) = (self.main, self.next);
        let Some(window) = veil(main, Rc::new(move |what| on_app(|a| a.film_window(id, &what))), &self.window) else { return false };
        self.next += 1;
        let heard = Rc::new(move |text: String, reply: Reply| {
            reply.send("");
            soon(main, move |_| {
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    on_app(|a| a.film_heard(id, v[0].as_str().unwrap_or_default(), &v[1]));
                }
            });
        });
        let script = Cow::Owned(screens::script("film"));
        let view = View::own(main, Own { host: "film", script, files: Rc::new(|path| screens::file("film", path)), beside: None, frame: None, heard });
        let (width, height) = window.size();
        window.add(&view);
        window.place(&view, Place { x: 0., y: 0., width, height });
        // The app's window has to be drawn when it comes, and until then nobody sees it.
        view.awake(true);
        self.ui.awake(true);
        if self.passing {
            window.show_aside();
        } else {
            window.show();
        }
        window.focus(&view);
        self.film = Some(Film { id, window, view, over: false });
        later(LONGEST, move |_| on_app(|a| a.end_film(id)));
        true
    }

    /// What the screens are told about the welcome.
    pub fn welcome(&self) -> Value {
        match &self.film {
            Some(film) if film.over => json!("filmed"),
            Some(_) => json!(false),
            None => json!(self.welcoming),
        }
    }

    /// It lies in front of everything only while you are in this app. Another program, or a question of the system, may come before it.
    fn film_window(&mut self, id: u32, what: &Happened) {
        #[cfg(target_os = "macos")]
        if let (Some(film), Happened::Focused | Happened::Blurred) = (self.film.as_ref().filter(|f| f.id == id && !f.over), what) {
            film.window.topmost(matches!(what, Happened::Focused) && !self.passing);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (id, what);
    }

    fn film_heard(&mut self, id: u32, kind: &str, data: &Value) {
        let own = self.window.bounds(self.main);
        let Some(film) = self.film.as_mut().filter(|f| f.id == id) else { return };
        match kind {
            "ready" => {
                let all = film.window.bounds(self.main);
                let at = json!({ "x": own.x - all.x, "y": own.y - all.y, "width": own.width, "height": own.height });
                film.view.script(&format!("hear.event('frame',{at})"));
            }
            "filmed" => {
                film.over = true;
                if !self.passing {
                    self.window.show();
                }
                self.push();
            }
            "left" => self.end_film(id),
            "trouble" => {
                eprintln!("The film reports: {data}");
                self.end_film(id);
            }
            _ => {}
        }
    }

    /// The app's window has drawn itself under the film.
    pub fn film_may_go(&self) {
        if let Some(film) = &self.film {
            film.view.script("hear.event('leave')");
        }
    }

    fn end_film(&mut self, id: u32) {
        let Some(film) = self.film.take_if(|f| f.id == id) else { return };
        if !film.over && !self.passing {
            self.window.show();
        }
        self.ui.awake(self.passing);
        self.push();
    }
}
