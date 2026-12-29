//! The app's menu and the menus under the mouse. A bar would take room from the page, so the keys work without one, and F10 opens all of it as one menu.
use super::{
    Main, View, quit,
    run::{key_pressed, soon},
    web::Web,
    window::{self, Frame},
};
use crate::common::{Does, Item, Role};
use std::{cell::RefCell, collections::HashSet, rc::Rc};
use windows::{
    Win32::{
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        UI::{
            Input::KeyboardAndMouse::{
                GetKeyState, MAPVK_VK_TO_CHAR, MapVirtualKeyW, VIRTUAL_KEY, VK_ADD, VK_C, VK_CONTROL, VK_F10, VK_F11, VK_LEFT, VK_LWIN, VK_MENU, VK_RIGHT,
                VK_RWIN, VK_SHIFT, VK_SUBTRACT, VK_TAB, VK_V,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyMenu, HMENU, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD,
                TPM_RIGHTBUTTON, TPM_TOPALIGN, TrackPopupMenuEx,
            },
        },
    },
    core::{HSTRING, PCSTR, PCWSTR, w},
};

type Act = Rc<dyn Fn()>;

#[derive(PartialEq)]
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

fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0.into()) < 0 }
}

/// The keys that are held while another one is pressed: Ctrl, Shift and Alt.
#[derive(Clone, Copy, PartialEq)]
struct Held(bool, bool, bool);

impl Key {
    fn is(&self, code: u32, held: Held) -> bool {
        let is = |k: VIRTUAL_KEY| code == u32::from(k.0);
        // What the key writes by itself on this keyboard.
        let writes = |c: char| char::from_u32(unsafe { MapVirtualKeyW(code, MAPVK_VK_TO_CHAR) } & 0x7fff_ffff).is_some_and(|w| w.to_lowercase().eq([c]));
        let named = match self.name.as_str() {
            "left" => is(VK_LEFT),
            "right" => is(VK_RIGHT),
            "tab" => is(VK_TAB),
            "=" => is(VK_ADD) || writes('=') || writes('+'),
            "-" => is(VK_SUBTRACT) || writes('-'),
            // Some keyboards have the numbers on Shift, and the key is the same.
            name => match name.as_bytes() {
                [n @ b'0'..=b'9'] => code == u32::from(*n),
                _ => name.chars().next().is_some_and(writes),
            },
        };
        // Plus is Shift with this key on most keyboards.
        named && (self.name == "=" || held.1 == self.shift) && held.0 == self.ctrl && held.2 == self.alt
    }

    fn shown(&self) -> String {
        let name = match self.name.as_str() {
            "left" => "Left".into(),
            "right" => "Right".into(),
            "tab" => "Tab".into(),
            "=" => "+".into(),
            other => other.to_uppercase(),
        };
        let part = |on: bool, name: &'static str| if on { name } else { "" };
        format!("{}{}{}{name}", part(self.ctrl, "Ctrl+"), part(self.alt, "Alt+"), part(self.shift, "Shift+"))
    }
}

/// What a role does here. The others mean nothing on Windows.
fn role(r: Role, main: Main) -> Option<Act> {
    let edit = |command: &'static str| -> Option<Act> {
        // The page that has the keyboard now. The menu will have it when something is chosen.
        let web = window::front()?.has_keyboard()?;
        Some(Rc::new(move || web.edit(command)))
    };
    let win = |f: fn(&Rc<Frame>)| -> Option<Act> { Some(Rc::new(move || window::front().iter().for_each(f))) };
    match r {
        Role::Quit => Some(Rc::new(move || quit(main))),
        Role::Undo => edit("undo"),
        Role::Redo => edit("redo"),
        Role::Cut => edit("cut"),
        Role::Copy => edit("copy"),
        Role::Paste => edit("paste"),
        Role::SelectAll => edit("selectAll"),
        Role::FullScreen => win(|w| w.fill(!w.is_full())),
        Role::Minimize => win(|w| w.minimize()),
        Role::Zoom => win(|w| w.swell()),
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

/// Menus are dark when the system is. Only the numbers of these two are known, not their names, so nothing happens where they are missing.
pub(super) fn dress() {
    unsafe {
        let Ok(lib) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        let get = |number: usize| GetProcAddress(lib, PCSTR(number as *const u8));
        if let Some((mode, flush)) = get(135).zip(get(136)) {
            // 1: as the system says.
            std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(i32) -> i32>(mode)(1);
            std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn()>(flush)();
        }
    }
}

/// A key goes down in this window. The page that has the keyboard gets it first, and what it has no use for is done here. True when nobody else is to hear of it.
pub(super) fn pressed(frame: &Rc<Frame>, code: u32, web: Option<&Rc<Web>>) -> bool {
    key_pressed();
    let main = frame.main;
    let held = Held(down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
    if down(VK_LWIN) || down(VK_RWIN) {
        return false;
    }
    let is = |k: VIRTUAL_KEY| code == u32::from(k.0);
    // In a terminal Ctrl+C stops a program, so there Shift is added for copying, as in other terminals.
    if let Some(web) = web.filter(|w| held == Held(true, true, false) && KEEPERS.with_borrow(|k| k.contains(&w.node.id())))
        && (is(VK_C) || is(VK_V))
    {
        web.edit(if is(VK_C) { "copy" } else { "paste" });
        return true;
    }
    let act: Option<Act> = if is(VK_F11) && held == Held(false, false, false) {
        let frame = frame.clone();
        Some(Rc::new(move || frame.fill(!frame.is_full())))
    } else if is(VK_F10) && held == Held(false, false, false) {
        Some(Rc::new(move || show(&BAR.with_borrow(Clone::clone), Some((12., 40.)), main)))
    } else {
        KEYS.with_borrow(|all| all.iter().find(|(k, _)| k.is(code, held)).map(|(_, f)| f.clone()))
    };
    match (act, web) {
        (Some(act), Some(web)) => {
            web.offer(act);
            false
        }
        (Some(act), None) => {
            soon(main, move |_| act());
            true
        }
        _ => false,
    }
}

impl View {
    /// For tests: does what the app's menu has for Ctrl and this letter.
    pub fn shortcut(&self, main: Main, letter: &str) {
        let act = key(&format!("cmd+{letter}")).and_then(|k| KEYS.with_borrow(|all| all.iter().find(|(x, _)| *x == k).map(|(_, f)| f.clone())));
        if let Some(act) = act {
            soon(main, move |_| act());
        }
    }
}

/// Fills a menu. What its lines do is collected in `acts`, and each line has its number there.
fn build(items: &[Item], acts: &mut Vec<Act>, main: Main) -> Option<HMENU> {
    let menu = unsafe { CreatePopupMenu() }.ok()?;
    let (mut line, mut any) = (false, false);
    for item in items.iter().filter(|i| !i.hidden) {
        let mut label = item.label.replace('&', "&&");
        if let Some(k) = key(item.key) {
            label = format!("{label}\t{}", k.shown());
        }
        let (mut how, act) = match &item.does {
            Does::Line => {
                line = any;
                continue;
            }
            Does::Services => continue,
            Does::Open(more) => {
                let Some(inner) = build(more, acts, main) else { continue };
                (MF_POPUP, Err(inner.0 as usize))
            }
            Does::Call(f) => (MF_STRING, Ok(f.clone())),
            Does::Role(r) => match role(*r, main) {
                Some(f) => (MF_STRING, Ok(f)),
                None => continue,
            },
        };
        if !item.on {
            how |= MF_GRAYED;
        }
        if item.ticked {
            how |= MF_CHECKED;
        }
        let number = act.map_or_else(
            |inner| inner,
            |f| {
                acts.push(f);
                acts.len()
            },
        );
        unsafe {
            if std::mem::take(&mut line) {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
            any |= AppendMenuW(menu, how, number, &HSTRING::from(label)).is_ok();
        }
    }
    Some(menu)
}

/// Opens a menu in the window you are using: there, or under the mouse. It returns when the menu is closed.
fn show(items: &[Item], at: Option<(f64, f64)>, main: Main) {
    let Some(frame) = window::front() else { return };
    let mut acts = Vec::new();
    let Some(menu) = build(items, &mut acts, main) else { return };
    let (x, y) = at.unwrap_or_else(|| frame.pointer());
    let to = frame.on_screen(x, y);
    // The menu hears the keyboard only while this window itself has it.
    let was = frame.has_keyboard();
    frame.alone();
    let chosen = unsafe {
        let flags = TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenuEx(menu, flags.0, to.x, to.y, frame.win, None).0;
        let _ = DestroyMenu(menu);
        chosen
    };
    if let Some(was) = was {
        frame.back_to(&was);
    }
    if let Some(act) = usize::try_from(chosen).ok().and_then(|n| n.checked_sub(1)).and_then(|n| acts.get(n)).cloned() {
        soon(main, move |_| act());
    }
}

/// Opens a menu under the mouse, on a later turn of the main loop.
pub fn pop(main: Main, items: Vec<Item>) {
    soon(main, move |main| show(&items, None, main));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_the_keys_of_a_mac_into_those_here() {
        let shown = |t| key(t).map(|k| k.shown());
        assert_eq!(shown("shift+cmd+t").as_deref(), Some("Ctrl+Shift+T"));
        assert_eq!(shown("ctrl+3").as_deref(), Some("Alt+3"));
        assert_eq!(shown("cmd+3").as_deref(), Some("Ctrl+3"));
        assert_eq!(shown("cmd+=").as_deref(), Some("Ctrl++"));
        assert_eq!(shown(""), None);
        let t = key("cmd+t").unwrap();
        assert!(t.is(u32::from(b'T'), Held(true, false, false)));
        assert!(!t.is(u32::from(b'T'), Held(true, true, false)) && !t.is(u32::from(b'T'), Held(true, false, true)));
        assert!(key("ctrl+3").unwrap().is(u32::from(b'3'), Held(false, false, true)));
    }
}
