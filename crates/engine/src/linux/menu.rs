//! The app's menu and the menus under the mouse. Linux has no bar at the top of the screen: the keys work without it, and F10 opens all of it as one menu.
use super::{Main, View, quit, run, run::soon, window};
use crate::common::{Does, Item, Role};
use gtk::{gdk, gio, glib, prelude::*};
use std::{cell::RefCell, collections::HashSet, rc::Rc, time::Duration};
use webkit6::prelude::*;

type Act = Rc<dyn Fn()>;

struct Key {
    ctrl: bool,
    shift: bool,
    alt: bool,
    name: String,
}

thread_local! {
    static BAR: RefCell<Rc<Vec<Item>>> = RefCell::default();
    static KEYS: RefCell<Vec<(Key, Act)>> = const { RefCell::new(Vec::new()) };
    /// Terminals. Ctrl with a letter means something of their own there.
    static KEEPERS: RefCell<HashSet<usize>> = RefCell::default();
}

/// Cmd on a Mac is Ctrl here. What a Mac has on Ctrl keeps it, except the numbers: Ctrl with a number already means a tab, so spaces are on Alt.
fn key(text: &str) -> Option<Key> {
    let mut k = Key { ctrl: false, shift: false, alt: false, name: String::new() };
    let mut cmd = false;
    for part in text.split('+').filter(|p| !p.is_empty()) {
        match part {
            "cmd" => cmd = true,
            "ctrl" => k.ctrl = true,
            "shift" => k.shift = true,
            "alt" => k.alt = true,
            name => k.name = name.into(),
        }
    }
    if k.ctrl && !cmd && k.name.parse::<u8>().is_ok() {
        (k.ctrl, k.alt) = (false, true);
    }
    k.ctrl |= cmd;
    (!k.name.is_empty()).then_some(k)
}

impl Key {
    fn is(&self, code: gdk::Key, mods: gdk::ModifierType) -> bool {
        let has = |m| mods.contains(m);
        let named = match self.name.as_str() {
            "left" => code == gdk::Key::Left,
            "right" => code == gdk::Key::Right,
            "tab" => matches!(code, gdk::Key::Tab | gdk::Key::ISO_Left_Tab),
            // Plus is Shift with this key on most keyboards.
            "=" => matches!(code, gdk::Key::equal | gdk::Key::plus | gdk::Key::KP_Add),
            "-" => matches!(code, gdk::Key::minus | gdk::Key::KP_Subtract),
            name => code.to_lower().to_unicode().is_some_and(|c| name.chars().eq([c])),
        };
        let shift = self.name == "=" || has(gdk::ModifierType::SHIFT_MASK) == self.shift;
        named
            && shift
            && has(gdk::ModifierType::CONTROL_MASK) == self.ctrl
            && has(gdk::ModifierType::ALT_MASK) == self.alt
            && !has(gdk::ModifierType::SUPER_MASK)
    }

    /// As GTK writes it.
    fn shown(&self) -> String {
        let name = match self.name.as_str() {
            "left" => "Left",
            "right" => "Right",
            "tab" => "Tab",
            "=" => "plus",
            "-" => "minus",
            "`" => "grave",
            "[" => "bracketleft",
            "]" => "bracketright",
            other => other,
        };
        let part = |on: bool, name: &str| if on { format!("<{name}>") } else { String::new() };
        format!("{}{}{}{name}", part(self.ctrl, "Control"), part(self.alt, "Alt"), part(self.shift, "Shift"))
    }
}

/// What a role does here. The others mean nothing on Linux.
fn role(r: Role, main: Main) -> Option<Act> {
    let edit = |command: &'static str| -> Option<Act> {
        // The page that has the keyboard now. The menu will have it when something is chosen.
        let web = GtkWindowExt::focus(&window::front()?.0)?.downcast::<webkit6::WebView>().ok()?;
        Some(Rc::new(move || web.execute_editing_command(command)))
    };
    let win = |f: fn(&gtk::Window)| -> Option<Act> {
        Some(Rc::new(move || {
            if let Some((w, _)) = window::front() {
                f(&w);
            }
        }))
    };
    match r {
        Role::Quit => Some(Rc::new(move || quit(main))),
        Role::Undo => edit("Undo"),
        Role::Redo => edit("Redo"),
        Role::Cut => edit("Cut"),
        Role::Copy => edit("Copy"),
        Role::Paste => edit("Paste"),
        Role::SelectAll => edit("SelectAll"),
        Role::FullScreen => win(|w| w.set_fullscreened(!w.is_fullscreen())),
        Role::Minimize => win(|w| w.minimize()),
        Role::Zoom => win(|w| if w.is_maximized() { w.unmaximize() } else { w.maximize() }),
        Role::About | Role::Hide | Role::HideOthers | Role::ShowAll => None,
    }
}

fn collect(items: &[Item], to: &mut Vec<(Key, Act)>) {
    for item in items.iter().filter(|i| i.on) {
        match &item.does {
            Does::Call(f) => to.extend(key(item.key).map(|k| (k, f.clone()))),
            Does::Open(more) => collect(more, to),
            _ => {}
        }
    }
}

/// Sets the app's menu.
pub fn menu_bar(_: Main, menus: Vec<Item>) {
    let mut keys = Vec::new();
    collect(&menus, &mut keys);
    KEYS.set(keys);
    BAR.set(Rc::new(menus));
}

pub(super) fn keeps(page: usize, yes: bool) {
    KEEPERS.with_borrow_mut(|k| if yes { k.insert(page) } else { k.remove(&page) });
}

/// Hears the keys of the app's menu in this window. The page gets every key first, and what it has no use for comes here.
pub(super) fn listen(win: &gtk::Window) {
    let first = gtk::EventControllerKey::new();
    first.set_propagation_phase(gtk::PropagationPhase::Capture);
    first.connect_key_pressed(|_, _, _, _| {
        run::key_pressed();
        glib::Propagation::Proceed
    });
    win.add_controller(first);
    let ears = gtk::EventControllerKey::new();
    let here = win.downgrade();
    ears.connect_key_pressed(move |_, code, _, mods| {
        let Some((win, main)) = here.upgrade().zip(Main::new()) else { return glib::Propagation::Proceed };
        if code == gdk::Key::F11 {
            win.set_fullscreened(!win.is_fullscreen());
            return glib::Propagation::Stop;
        }
        let plain = !mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK);
        if code == gdk::Key::F10 && plain {
            show(&BAR.with_borrow(Clone::clone), Some((12., 40.)), main);
            return glib::Propagation::Stop;
        }
        // In a terminal Ctrl+C stops a program, so there Shift is added for copying, as everywhere on Linux.
        let web = GtkWindowExt::focus(&win).and_downcast::<webkit6::WebView>().filter(|w| KEEPERS.with_borrow(|k| k.contains(&(w.as_ptr() as usize))));
        let clip = match code.to_lower() {
            gdk::Key::c => Some("Copy"),
            gdk::Key::v => Some("Paste"),
            _ => None,
        };
        if let Some((web, command)) = web.zip(clip).filter(|_| mods.contains(gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::CONTROL_MASK)) {
            web.execute_editing_command(command);
            return glib::Propagation::Stop;
        }
        let act = KEYS.with_borrow(|all| all.iter().find(|(k, _)| k.is(code, mods)).map(|(_, f)| f.clone()));
        act.map_or(glib::Propagation::Proceed, |f| {
            soon(main, move |_| f());
            glib::Propagation::Stop
        })
    });
    win.add_controller(ears);
}

impl View {
    /// For tests: does what the app's menu has for Ctrl and this letter.
    pub fn shortcut(&self, main: Main, letter: &str) {
        let name = format!("cmd+{letter}");
        let act = key(&name).and_then(|k| KEYS.with_borrow(|all| all.iter().find(|(x, _)| x.shown() == k.shown()).map(|(_, f)| f.clone())));
        if let Some(act) = act {
            soon(main, move |_| act());
        }
    }
}

fn build(items: &[Item], group: &gio::SimpleActionGroup, main: Main) -> gio::Menu {
    let (menu, mut part) = (gio::Menu::new(), gio::Menu::new());
    let label = |i: &Item| i.label.replace('_', "__");
    for item in items.iter().filter(|i| !i.hidden) {
        let act = match &item.does {
            Does::Line => {
                if part.n_items() > 0 {
                    menu.append_section(None, &part);
                    part = gio::Menu::new();
                }
                None
            }
            Does::Open(more) => {
                part.append_submenu(Some(&label(item)), &build(more, group, main));
                None
            }
            Does::Services => None,
            Does::Call(f) => Some(f.clone()),
            Does::Role(r) => role(*r, main),
        };
        let Some(act) = act else { continue };
        let name = format!("n{}", group.list_actions().len());
        let action = if item.ticked { gio::SimpleAction::new_stateful(&name, None, &true.to_variant()) } else { gio::SimpleAction::new(&name, None) };
        action.set_enabled(item.on);
        action.connect_activate(move |_, _| {
            let act = act.clone();
            soon(main, move |_| act());
        });
        group.add_action(&action);
        let entry = gio::MenuItem::new(Some(&label(item)), Some(&format!("menu.{name}")));
        if let Some(k) = key(item.key) {
            entry.set_attribute_value("accel", Some(&k.shown().to_variant()));
        }
        part.append_item(&entry);
    }
    if part.n_items() > 0 {
        menu.append_section(None, &part);
    }
    menu
}

/// Opens a menu in the window you are using: there, or under the mouse.
fn show(items: &[Item], at: Option<(f64, f64)>, main: Main) {
    let Some((win, stage)) = window::front() else { return };
    let group = gio::SimpleActionGroup::new();
    let menu = gtk::PopoverMenu::from_model_full(&build(items, &group, main), gtk::PopoverMenuFlags::NESTED);
    menu.insert_action_group("menu", Some(&group));
    let (x, y) = at.or_else(|| window::pointer(&win)).unwrap_or((12., 40.));
    let was = GtkWindowExt::focus(&win);
    menu.set_parent(&stage);
    menu.set_has_arrow(false);
    menu.set_halign(gtk::Align::Start);
    menu.set_position(gtk::PositionType::Bottom);
    menu.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    menu.connect_closed(move |menu| {
        if let Some(was) = &was {
            was.grab_focus();
        }
        // What was chosen is done after the menu closes, and it needs the menu for that.
        let menu = menu.clone();
        glib::timeout_add_local_once(Duration::from_millis(200), move || menu.unparent());
    });
    menu.popup();
}

/// Opens a menu under the mouse, on a later turn of the main loop.
pub fn pop(main: Main, items: Vec<Item>) {
    soon(main, move |main| show(&items, None, main));
}
