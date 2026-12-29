//! The app's own questions, and where to save or which file to open. They hang on the window they belong to.
use super::{Main, window::front};
use crate::common::Question;
use gtk::{gio, glib, prelude::*};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Asks, and gives the number of the button. Without a window to hang on, the answer is `escape`.
pub fn ask(main: Main, over: Option<gtk::Window>, q: &Question, done: impl Fn(usize) + 'static) {
    asked(main, over, q, None, move |n, _| done(n));
}

fn line(text: &str, class: Option<&str>) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_xalign(0.);
    label.set_max_width_chars(48);
    if let Some(class) = class {
        label.add_css_class(class);
    }
    label
}

pub(super) fn asked(_: Main, over: Option<gtk::Window>, q: &Question, field: Option<&str>, done: impl Fn(usize, String) + 'static) {
    let Some(over) = over.or_else(|| front().map(|f| f.0)) else { return done(q.escape, String::new()) };
    let win = gtk::Window::builder().transient_for(&over).modal(true).resizable(false).title(q.text).build();
    let all = gtk::Box::new(gtk::Orientation::Vertical, 10);
    [gtk::prelude::WidgetExt::set_margin_top, WidgetExt::set_margin_bottom, WidgetExt::set_margin_start, WidgetExt::set_margin_end]
        .iter()
        .for_each(|f| f(&all, 20));
    all.append(&line(q.text, Some("heading")));
    if !q.detail.is_empty() {
        all.append(&line(q.detail, None));
    }
    let input = field.map(|text| {
        let input = gtk::Entry::new();
        input.set_text(text);
        input.set_activates_default(true);
        all.append(&input);
        input
    });
    let done = Rc::new(done);
    let (answered, typed) = (Rc::new(Cell::new(false)), input.clone());
    let end: Rc<dyn Fn(&gtk::Window, usize)> = Rc::new(move |win, n| {
        if !answered.replace(true) {
            let text = typed.as_ref().map(|i| i.text().to_string()).unwrap_or_default();
            win.destroy();
            done(n, text);
        }
    });
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_halign(gtk::Align::End);
    row.set_margin_top(8);
    // The first one is on the right.
    for (i, label) in q.buttons.iter().enumerate().rev() {
        let button = gtk::Button::with_label(label);
        let (end, w) = (end.clone(), win.downgrade());
        button.connect_clicked(move |_| {
            if let Some(w) = w.upgrade() {
                end(&w, i);
            }
        });
        row.append(&button);
        if i == q.usual {
            button.add_css_class(if q.warning { "destructive-action" } else { "suggested-action" });
            win.set_default_widget(Some(&button));
            if input.is_none() {
                button.grab_focus();
            }
        }
    }
    all.append(&row);
    win.set_child(Some(&all));
    let (escape, keys) = (q.escape, gtk::EventControllerKey::new());
    let (stop, w) = (end.clone(), win.downgrade());
    keys.connect_key_pressed(move |_, key, _, _| match w.upgrade() {
        Some(w) if key == gtk::gdk::Key::Escape => {
            stop(&w, escape);
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    });
    win.add_controller(keys);
    win.connect_close_request(move |w| {
        end(w, escape);
        glib::Propagation::Stop
    });
    win.present();
}

/// Asks where to save a file. Nothing means that the person changed their mind.
pub fn save_as(_: Main, over: Option<gtk::Window>, name: &str, folder: Option<&Path>, done: impl Fn(Option<PathBuf>) + 'static) {
    let Some(over) = over.or_else(|| front().map(|f| f.0)) else { return done(None) };
    let panel = gtk::FileDialog::builder().initial_name(name).build();
    if let Some(folder) = folder {
        panel.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    panel.save(Some(&over), None::<&gio::Cancellable>, move |file| done(file.ok().and_then(|f| f.path())));
}

/// Asks for a folder. Nothing means that the person changed their mind.
pub fn choose_folder(_: Main, over: Option<gtk::Window>, folder: Option<&Path>, done: impl Fn(Option<PathBuf>) + 'static) {
    let Some(over) = over.or_else(|| front().map(|f| f.0)) else { return done(None) };
    let panel = gtk::FileDialog::new();
    if let Some(folder) = folder {
        panel.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    panel.select_folder(Some(&over), None::<&gio::Cancellable>, move |file| done(file.ok().and_then(|f| f.path())));
}

/// Files for a page's file field.
pub(super) fn files(over: Option<gtk::Window>, many: bool, filter: Option<gtk::FileFilter>, done: impl Fn(Vec<PathBuf>) + 'static) {
    let Some(over) = over.or_else(|| front().map(|f| f.0)) else { return done(Vec::new()) };
    let panel = gtk::FileDialog::new();
    panel.set_default_filter(filter.as_ref());
    if many {
        panel.open_multiple(Some(&over), None::<&gio::Cancellable>, move |all| {
            done(all.map(|all| all.iter::<gio::File>().flatten().filter_map(|f| f.path()).collect()).unwrap_or_default());
        });
    } else {
        panel.open(Some(&over), None::<&gio::Cancellable>, move |file| done(file.ok().and_then(|f| f.path()).into_iter().collect()));
    }
}
