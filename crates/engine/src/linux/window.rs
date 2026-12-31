//! A window whose whole area is ours. Its three round buttons are drawn here, because Linux has none that float over a page.
use super::{Layer, Main, hands, menu, run::soon, stage::Stage};
use crate::common::{Happened, Look, Place};
use gtk::{gdk, gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
};

const STYLE: &str = "
window.engine-main { background-color: GROUND; }
window.engine-main.engine-night { background-color: #0a0909; }
window.engine-main.csd { border-radius: 12px; }
window.engine-main.csd.maximized, window.engine-main.csd.fullscreen, window.engine-main.csd.tiled { border-radius: 0; }
window.engine-main > .engine-stage { border-radius: 12px; }
window.engine-main.maximized > .engine-stage, window.engine-main.fullscreen > .engine-stage, window.engine-main.tiled > .engine-stage, window.engine-main.solid-csd > .engine-stage { border-radius: 0; }
window.engine-clear, window.engine-clear > .engine-stage { background: none; box-shadow: none; border: none; outline: none; }
.engine-lights button { min-width: 14px; min-height: 14px; padding: 0; margin: 0; border: none; border-radius: 50%; box-shadow: none; outline: none; background-image: none; }
.engine-lights button image { -gtk-icon-size: 8px; color: rgba(0, 0, 0, .55); opacity: 0; }
.engine-lights:hover button image { opacity: 1; }
.engine-lights .close { background-color: #ff5f57; } .engine-lights .least { background-color: #febc2e; } .engine-lights .most { background-color: #28c840; }
.engine-lights button:active { filter: brightness(.8); }
window:backdrop .engine-lights:not(:hover) button { background-color: rgba(128, 128, 128, .45); }
";
/// What is behind the sidebar, where the Mac shows its frosted glass.
const GROUND: [&str; 2] = ["#e9e9eb", "#27272a"];

struct Known {
    win: glib::WeakRef<gtk::Window>,
    stage: glib::WeakRef<Stage>,
}

thread_local! {
    static ALL: RefCell<Vec<Known>> = const { RefCell::new(Vec::new()) };
    static ROUNDS: RefCell<(Option<gtk::CssProvider>, BTreeSet<i64>)> = const { RefCell::new((None, BTreeSet::new())) };
}

fn provider() -> gtk::CssProvider {
    let made = gtk::CssProvider::new();
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &made, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
    made
}

/// The app's own look, and light or dark as the desktop has it.
pub(super) fn dress(_: Main) {
    let style = provider();
    let Some(settings) = gtk::Settings::default() else { return };
    let paint = move |s: &gtk::Settings| style.load_from_string(&STYLE.replace("GROUND", GROUND[usize::from(is_dark(s))]));
    paint(&settings);
    settings.connect_gtk_application_prefer_dark_theme_notify(paint);
    follow_desktop();
}

pub(super) fn is_dark(settings: &gtk::Settings) -> bool {
    settings.is_gtk_application_prefer_dark_theme() || settings.gtk_theme_name().is_some_and(|n| n.to_lowercase().ends_with("dark"))
}

/// GTK alone does not hear when the desktop turns dark. Every desktop says so in the same place.
fn follow_desktop() {
    const PLACE: &str = "org.freedesktop.appearance";
    fn inner(v: glib::Variant) -> glib::Variant {
        v.as_variant().map_or(v, inner)
    }
    let set = |v: glib::Variant| {
        if let Some((s, how)) = gtk::Settings::default().zip(inner(v).get::<u32>()) {
            s.set_gtk_application_prefer_dark_theme(how == 1);
        }
    };
    glib::spawn_future_local(async move {
        let (name, path) = ("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop");
        let flags = gio::DBusProxyFlags::NONE;
        let Ok(portal) = gio::DBusProxy::for_bus_future(gio::BusType::Session, flags, None, name, path, "org.freedesktop.portal.Settings").await else {
            return;
        };
        portal.connect_g_signal(move |_, _, signal, what| {
            if signal == "SettingChanged"
                && what.n_children() == 3
                && what.child_value(0).str() == Some(PLACE)
                && what.child_value(1).str() == Some("color-scheme")
            {
                set(what.child_value(2));
            }
        });
        let asked = (PLACE, "color-scheme").to_variant();
        if let Ok(now) = portal.call_future("Read", Some(&asked), gio::DBusCallFlags::NONE, 2000).await
            && now.n_children() > 0
        {
            set(now.child_value(0));
        }
        // It hears of changes only while it is there.
        std::mem::forget(portal);
    });
}

/// Cuts the corners of a view.
pub(super) fn rounded(widget: &gtk::Widget, radius: f64) {
    const NAME: &str = "engine-round-";
    let (step, had) = ((radius * 2.).round() as i64, widget.css_classes().into_iter().find(|c| c.starts_with(NAME)));
    let class = format!("{NAME}{step}");
    if had.as_deref() == (step > 0).then_some(class.as_str()) {
        return;
    }
    if let Some(had) = had {
        widget.remove_css_class(&had);
    }
    widget.set_overflow(if step > 0 { gtk::Overflow::Hidden } else { gtk::Overflow::Visible });
    if step > 0 {
        ROUNDS.with_borrow_mut(|(style, all)| {
            if all.insert(step) {
                let text: String = all.iter().map(|s| format!(".{NAME}{s} {{ border-radius: {}px; }}\n", *s as f64 / 2.)).collect();
                style.get_or_insert_with(provider).load_from_string(&text);
            }
        });
        widget.add_css_class(&class);
    }
}

/// The window the person is using, or the first one that can be seen.
pub(super) fn front() -> Option<(gtk::Window, Stage)> {
    ALL.with_borrow(|all| {
        let there: Vec<_> = all.iter().filter_map(|k| k.win.upgrade().zip(k.stage.upgrade())).filter(|(w, _)| w.is_visible()).collect();
        there.iter().find(|(w, _)| w.is_active()).or(there.first()).cloned()
    })
}

/// Where the mouse is in that window.
pub(super) fn pointer(win: &gtk::Window) -> Option<(f64, f64)> {
    let surface = win.surface()?;
    let mouse = surface.display().default_seat()?.pointer()?;
    let (x, y, _) = surface.device_position(&mouse)?;
    let (left, top) = win.surface_transform();
    Some((x - left, y - top))
}

pub struct Window {
    pub(super) win: gtk::Window,
    pub(super) stage: Stage,
    lights: gtk::Box,
    /// Where the app wants it. Linux tells no program where its windows are, so this is only what the app believes.
    at: Cell<(f64, f64)>,
    first: (f64, f64),
    clear: bool,
    /// The parts that take clicks. Without this, all of it.
    reach: Rc<RefCell<Option<Vec<Place>>>>,
}

impl Window {
    pub fn new(main: Main, look: &Look, heard: Rc<dyn Fn(Happened)>) -> Self {
        let win = gtk::Window::new();
        win.add_css_class("engine-main");
        win.set_default_size(look.width as i32, look.height as i32);
        // With a title bar of its own, which nobody sees, GTK gives the window its shadow, its round corners and edges to pull at.
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.set_visible(false);
        win.set_titlebar(Some(&bar));
        let window = Self::dressed(main, win, look, heard, false);
        window.stage.set_size_request(look.least.0 as i32, look.least.1 as i32);
        window.stage.set_overflow(gtk::Overflow::Hidden);
        window
    }

    /// A window of which only what is drawn in it can be seen.
    pub fn glass(main: Main, look: &Look, heard: Rc<dyn Fn(Happened)>) -> Self {
        let win = gtk::Window::new();
        win.add_css_class("engine-clear");
        win.set_decorated(false);
        win.set_resizable(false);
        let window = Self::dressed(main, win, look, heard, true);
        window.stage.set_size_request(look.width as i32, look.height as i32);
        window
    }

    fn dressed(main: Main, win: gtk::Window, look: &Look, heard: Rc<dyn Fn(Happened)>, clear: bool) -> Self {
        win.set_title(Some(look.title));
        let stage = Stage::new();
        stage.add_css_class("engine-stage");
        win.set_child(Some(&stage));
        let tell: Rc<dyn Fn(Happened)> = Rc::new(move |what| {
            let heard = heard.clone();
            soon(main, move |_| heard(what));
        });
        let say = tell.clone();
        stage.on_size(move || say(Happened::Resized));
        let say = tell.clone();
        win.connect_is_active_notify(move |w| say(if w.is_active() { Happened::Focused } else { Happened::Blurred }));
        let say = tell.clone();
        win.connect_fullscreened_notify(move |w| say(Happened::Full(w.is_fullscreen())));
        // The app is told and ends itself, because something may have to be asked first.
        win.connect_close_request(move |_| {
            tell(Happened::Closed);
            glib::Propagation::Stop
        });
        menu::listen(&win);
        let reach: Rc<RefCell<Option<Vec<Place>>>> = Rc::default();
        if clear {
            let reach = reach.clone();
            win.connect_realize(move |w| {
                if let Some(surface) = w.surface() {
                    let reach = reach.clone();
                    surface.connect_layout(move |s, _, _| cut(s, reach.borrow().as_deref()));
                }
            });
        }
        let lights = lights(&win);
        stage.add(&lights);
        ALL.with_borrow_mut(|all| {
            all.retain(|k| k.win.upgrade().is_some());
            all.push(Known { win: win.downgrade(), stage: stage.downgrade() });
        });
        let window = Self { win, stage, lights, at: Cell::new((0., 0.)), first: (look.width, look.height), clear, reach };
        window.lights(look.buttons);
        window
    }

    /// Only the Mac moves its buttons by itself.
    pub fn settle(&self) {}

    pub fn show(&self) {
        self.win.present();
    }

    /// You are working in it.
    pub fn active(&self) -> bool {
        self.win.is_active()
    }

    /// It can be seen, as far as this app knows.
    pub fn visible(&self) -> bool {
        let away = gdk::ToplevelState::MINIMIZED | gdk::ToplevelState::SUSPENDED;
        self.win.is_visible() && !self.win.surface().and_downcast::<gdk::Toplevel>().is_some_and(|t| t.state().intersects(away))
    }

    pub fn size(&self) -> (f64, f64) {
        match (self.stage.width(), self.stage.height()) {
            (w, h) if w > 0 && h > 0 => (w.into(), h.into()),
            _ => self.first,
        }
    }

    pub fn set_title(&self, text: &str) {
        self.win.set_title(Some(text));
    }

    /// Black behind everything, while the welcome lies over it.
    pub fn night(&self, yes: bool) {
        if yes {
            self.win.add_css_class("engine-night");
        } else {
            self.win.remove_css_class("engine-night");
        }
    }

    pub fn show_buttons(&self, yes: bool) {
        self.lights.set_visible(yes);
    }

    /// Gives a view the keyboard.
    pub fn focus(&self, view: &dyn Layer) {
        if let Some(inner) = view.inner() {
            inner.grab_focus();
        }
    }

    /// Lets the person move the window with the mouse button that is down now.
    pub fn drag(&self, _: Main) {
        let Some(surface) = self.win.surface() else { return };
        let Some(mouse) = surface.display().default_seat().and_then(|s| s.pointer()) else { return };
        let (x, y) = surface.device_position(&mouse).map_or((0., 0.), |(x, y, _)| (x, y));
        if let Ok(top) = surface.downcast::<gdk::Toplevel>() {
            top.begin_move(&mouse, 1, x, y, gdk::CURRENT_TIME);
        }
    }

    /// For tests: there, without asking for the keyboard.
    pub fn show_aside(&self) {
        self.win.set_visible(true);
    }

    /// For tests: a click on the red button.
    #[cfg(debug_assertions)]
    pub fn press_close(&self) {
        if let Some(button) = self.lights.first_child().and_downcast::<gtk::Button>() {
            button.emit_clicked();
        }
    }

    /// For tests: the sizes of all windows of this app that are on the screen, whoever still knows them.
    #[cfg(debug_assertions)]
    pub fn on_screen(_: Main) -> Vec<(f64, f64)> {
        gtk::Window::list_toplevels().iter().filter(|w| w.is_visible()).map(|w| (w.width().into(), w.height().into())).collect()
    }

    /// What a double click on a title bar does.
    pub fn zoom(&self) {
        swell(&self.win);
    }

    /// Puts a view on top of the others, or brings it back to the top.
    pub fn add(&self, view: &dyn Layer) {
        self.stage.add(view.outer());
        self.stage.add(&self.lights);
    }

    pub fn place(&self, view: &dyn Layer, at: Place) {
        self.stage.place(view.outer(), Some(at));
        view.placed();
    }

    /// For tests: the mouse goes there, and may press its button. It is given to the page that a real one would reach.
    pub fn mouse(&self, x: f64, y: f64, press: bool) {
        hands::reach_in(&self.stage, x, y, press);
    }

    pub fn bounds(&self, _: Main) -> Place {
        let ((x, y), (width, height)) = (self.at.get(), self.size());
        Place { x, y, width, height }
    }

    /// Gives it a size. Where it goes is for the desktop to say.
    pub fn put(&self, _: Main, to: Place, _: bool) {
        self.at.set((to.x, to.y));
        if self.clear {
            self.stage.set_size_request(to.width as i32, to.height as i32);
        } else {
            self.win.set_default_size(to.width as i32, to.height as i32);
        }
    }

    /// Moves the window's own buttons.
    pub fn lights(&self, at: (f64, f64)) {
        self.stage.place(&self.lights, Some(Place { x: at.0, y: at.1, width: 60., height: 14. }));
    }

    /// Hands every click to whatever is behind it.
    pub fn through(&self, yes: bool) {
        self.reach(yes.then(Vec::new));
    }

    /// Takes clicks only in these places, and hands all others to whatever is behind it.
    pub fn reach(&self, parts: Option<Vec<Place>>) {
        self.reach.replace(parts);
        if let Some(surface) = self.win.surface() {
            cut(&surface, self.reach.borrow().as_deref());
        }
    }

    /// Shows it above the window you use. Without saying whose it is, some desktops would put it behind.
    pub fn appear(&self) {
        if let Some((over, _)) = front().filter(|(w, _)| *w != self.win) {
            self.win.set_transient_for(Some(&over));
        }
        self.win.set_visible(true);
    }

    /// Floats above the app's other windows, or is one like any other. Above other apps it never is here, so nothing changes while you are in one.
    pub fn float(&self, yes: bool, over: &Window) {
        if yes || over.win.is_active() {
            self.win.set_transient_for(yes.then_some(&over.win));
        }
    }

    /// For tests: a mouse button goes down (0), moves (1) or comes up (2) here. Only down does something: Linux lets no program make up a mouse.
    #[cfg(debug_assertions)]
    pub fn finger(&self, x: f64, y: f64, what: u8) {
        if what == 0 {
            self.mouse(x, y, true);
        }
    }

    pub fn is_front(&self) -> bool {
        self.win.is_active()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.win.destroy();
    }
}

fn cut(surface: &gdk::Surface, parts: Option<&[Place]>) {
    let region = parts.map(|parts| {
        let on = |p: &Place| gtk::cairo::RectangleInt::new(p.x.floor() as i32, p.y.floor() as i32, p.width.ceil() as i32, p.height.ceil() as i32);
        gtk::cairo::Region::create_rectangles(&parts.iter().map(on).collect::<Vec<_>>())
    });
    surface.set_input_region(region.as_ref());
}

fn swell(win: &gtk::Window) {
    if win.is_maximized() { win.unmaximize() } else { win.maximize() }
}

fn lights(win: &gtk::Window) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    row.add_css_class("engine-lights");
    let acts: [(&str, &str, &str, fn(&gtk::Window)); 3] = [
        ("close", "window-close-symbolic", "Close", |w| w.close()),
        ("least", "window-minimize-symbolic", "Minimize", |w| w.minimize()),
        ("most", "window-maximize-symbolic", "Maximize", swell),
    ];
    for (class, icon, name, act) in acts {
        let button = gtk::Button::from_icon_name(icon);
        button.add_css_class(class);
        button.set_focusable(false);
        button.set_focus_on_click(false);
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        let win = win.downgrade();
        button.connect_clicked(move |_| {
            if let Some(win) = win.upgrade() {
                act(&win);
            }
        });
        row.append(&button);
    }
    row
}
