//! The menu bar and the menus under the mouse. Both are described the same way, and choosing an item gives its number back.
use super::{Main, run::soon};
use crate::common::{Does, Item, Role};
use block2::RcBlock;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::Sel, sel};
use objc2_app_kit::{NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSEvent, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{NSObject, NSObjectProtocol, NSRunLoop, NSString};
use std::rc::Rc;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<dyn Fn()>]
    struct Chosen;

    unsafe impl NSObjectProtocol for Chosen {}

    impl Chosen {
        #[unsafe(method(chosen:))]
        fn chosen(&self, _: &NSMenuItem) {
            let f = self.ivars().clone();
            soon(self.mtm(), move |_| f());
        }
    }
);

/// The Mac's own name for a role, and its usual key.
fn role(r: Role) -> (Sel, &'static str) {
    match r {
        Role::About => (sel!(orderFrontStandardAboutPanel:), ""),
        Role::Hide => (sel!(hide:), "cmd+h"),
        Role::HideOthers => (sel!(hideOtherApplications:), "alt+cmd+h"),
        Role::ShowAll => (sel!(unhideAllApplications:), ""),
        Role::Quit => (sel!(terminate:), "cmd+q"),
        Role::Undo => (sel!(undo:), "cmd+z"),
        Role::Redo => (sel!(redo:), "shift+cmd+z"),
        Role::Cut => (sel!(cut:), "cmd+x"),
        Role::Copy => (sel!(copy:), "cmd+c"),
        Role::Paste => (sel!(paste:), "cmd+v"),
        Role::SelectAll => (sel!(selectAll:), "cmd+a"),
        Role::FullScreen => (sel!(toggleFullScreen:), "ctrl+cmd+f"),
        Role::Minimize => (sel!(performMiniaturize:), "cmd+m"),
        Role::Zoom => (sel!(performZoom:), ""),
    }
}

fn key(text: &str) -> (String, NSEventModifierFlags) {
    let mut flags = NSEventModifierFlags::empty();
    let mut name = String::new();
    for part in text.split('+').filter(|p| !p.is_empty()) {
        match part {
            "cmd" => flags |= NSEventModifierFlags::Command,
            "shift" => flags |= NSEventModifierFlags::Shift,
            "alt" => flags |= NSEventModifierFlags::Option,
            "ctrl" => flags |= NSEventModifierFlags::Control,
            // The characters AppKit gives these keys.
            "left" => name = '\u{f702}'.into(),
            "right" => name = '\u{f703}'.into(),
            "tab" => name = '\t'.into(),
            other => name = other.into(),
        }
    }
    (name, flags)
}

pub(super) fn build(main: Main, title: &str, items: Vec<Item>) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(main), &NSString::from_str(title));
    menu.setAutoenablesItems(false);
    for item in items {
        if matches!(item.does, Does::Line) {
            menu.addItem(&NSMenuItem::separatorItem(main));
            continue;
        }
        let (action, usual) = match &item.does {
            Does::Role(r) => {
                let (action, usual) = role(*r);
                (Some(action), usual)
            }
            Does::Call(_) => (Some(sel!(chosen:)), ""),
            _ => (None, ""),
        };
        let (letter, flags) = key(if item.key.is_empty() { usual } else { item.key });
        let made = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(main), &NSString::from_str(&item.label), action, &NSString::from_str(&letter))
        };
        made.setKeyEquivalentModifierMask(flags);
        made.setEnabled(item.on);
        made.setState(if item.ticked { NSControlStateValueOn } else { NSControlStateValueOff });
        if item.hidden {
            made.setHidden(true);
            made.setAllowsKeyEquivalentWhenHidden(true);
        }
        match item.does {
            Does::Call(f) => {
                let target: Retained<Chosen> = unsafe { msg_send![super(Chosen::alloc(main).set_ivars(f)), init] };
                // The item does not keep its target alive, but it does keep what it stands for.
                unsafe {
                    made.setTarget(Some(&target));
                    made.setRepresentedObject(Some(&target));
                }
            }
            Does::Open(items) => made.setSubmenu(Some(&build(main, &item.label, items))),
            Does::Services => {
                let menu = NSMenu::initWithTitle(NSMenu::alloc(main), &NSString::from_str(&item.label));
                made.setSubmenu(Some(&menu));
                NSApplication::sharedApplication(main).setServicesMenu(Some(&menu));
            }
            _ => {}
        }
        menu.addItem(&made);
    }
    menu
}

/// Sets the menu bar. The first menu is the app's own.
pub fn menu_bar(main: Main, menus: Vec<Item>) {
    NSApplication::sharedApplication(main).setMainMenu(Some(&build(main, "", menus)));
}

/// Opens a menu under the mouse, on a later turn of the main loop.
pub fn pop(main: Main, items: Vec<Item>) {
    let menu = build(main, "", items);
    // Not through `soon`: while a menu is open the main loop runs inside this call, and work from there would have to wait until the menu closes.
    let block = RcBlock::new(move || {
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
    });
    unsafe { NSRunLoop::mainRunLoop().performBlock(&block) };
}
