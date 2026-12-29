//! What has a place in the window, and the developer tools: WebKit's own Web Inspector, in a place of the app's choosing.
use super::{Main, View, stage, stage::Stage, window::rounded};
use gtk::prelude::*;
use webkit6::prelude::*;

/// Something with a place in the window.
pub trait Layer {
    /// All of it.
    fn outer(&self) -> &gtk::Widget;
    /// Always the same for the same one, wherever the app keeps it.
    fn id(&self) -> usize {
        self.outer().as_ptr() as usize
    }

    /// The part that takes the keyboard.
    fn inner(&self) -> Option<gtk::Widget>;

    /// Its place in the window has been set.
    fn placed(&self) {}

    fn hide(&self, yes: bool) {
        self.outer().set_visible(!yes);
    }

    fn round(&self, radius: f64) {
        rounded(self.outer(), radius);
    }
}

/// The open tools of one page. They close when this is dropped.
pub struct Tools {
    outer: gtk::Widget,
    inspector: webkit6::WebInspector,
}

impl View {
    /// Opens the developer tools of this page.
    pub fn tools(&self, _: Main) -> Option<Tools> {
        let inspector = self.web.inspector()?;
        let outer = Stage::new();
        // WebKit asks where they should go, each time it would open a window for them or put them next to the page.
        let here = {
            let outer = outer.downgrade();
            move |i: &webkit6::WebInspector| {
                if let Some((outer, view)) = outer.upgrade().zip(i.web_view()) {
                    outer.add(&view);
                }
                true
            }
        };
        let signals = [
            inspector.connect_open_window(here.clone()),
            inspector.connect_attach(here),
            inspector.connect_detach(|_| true),
            inspector.connect_bring_to_front(|_| true),
        ];
        inspector.show();
        // They belong to this place. Tools opened again get new ones.
        let keep = std::cell::Cell::new(Some(signals));
        inspector.connect_closed(move |i| keep.take().into_iter().flatten().for_each(|s| i.disconnect(s)));
        Some(Tools { outer: outer.upcast(), inspector })
    }
}

impl Tools {
    /// Asks whether they are there and ready to be seen.
    pub fn ready(&self, done: impl Fn(bool) + 'static) {
        done(self.inner().is_some());
    }

    /// WebKit lets nobody run a script in the tools' own page here.
    pub fn ask(&self, _: &str, done: impl Fn(Result<String, String>) + 'static) {
        done(Err("not on this system".into()));
    }

    /// A PNG of the tools, for tests.
    pub fn picture(&self, done: impl Fn(Option<Vec<u8>>) + 'static) {
        done(super::shot::of_widget(&self.outer));
    }
}

impl Layer for Tools {
    fn outer(&self) -> &gtk::Widget {
        &self.outer
    }

    fn inner(&self) -> Option<gtk::Widget> {
        self.outer.first_child()
    }
}

impl Drop for Tools {
    fn drop(&mut self) {
        self.inspector.close();
        stage::leave(&self.outer);
    }
}
