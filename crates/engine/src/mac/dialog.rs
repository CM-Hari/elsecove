//! The Mac's own questions: alerts, and where to save or which file to open. They hang on the window they belong to.
use super::Main;
use crate::common::Question;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication, NSModalResponse, NSModalResponseOK, NSOpenPanel, NSSavePanel, NSTextField, NSWindow,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString, NSURL};
use std::path::{Path, PathBuf};

/// The window the person is using, unless a test keeps the app out of sight.
fn front(main: Main) -> Option<Retained<NSWindow>> {
    let app = NSApplication::sharedApplication(main);
    app.mainWindow().or_else(|| app.keyWindow())
}

/// Asks, and gives the number of the button. Without a window to hang on, the answer is `escape`.
pub fn ask(main: Main, over: Option<Retained<NSWindow>>, q: &Question, done: impl Fn(usize) + 'static) {
    asked(main, over, q, None, move |n, _| done(n));
}

pub(super) fn asked(main: Main, over: Option<Retained<NSWindow>>, q: &Question, field: Option<&str>, done: impl Fn(usize, String) + 'static) {
    let Some(over) = over.or_else(|| front(main)) else { return done(q.escape, String::new()) };
    let alert = NSAlert::new(main);
    alert.setMessageText(&NSString::from_str(q.text));
    alert.setInformativeText(&NSString::from_str(q.detail));
    alert.setAlertStyle(if q.warning { NSAlertStyle::Warning } else { NSAlertStyle::Informational });
    for (i, label) in q.buttons.iter().enumerate() {
        let button = alert.addButtonWithTitle(&NSString::from_str(label));
        button.setKeyEquivalent(&NSString::from_str(if i == q.usual {
            "\r"
        } else if i == q.escape {
            "\u{1b}"
        } else {
            ""
        }));
    }
    let input = field.map(|text| {
        let input = NSTextField::textFieldWithString(&NSString::from_str(text), main);
        input.setFrame(CGRect::new(CGPoint::new(0., 0.), CGSize::new(260., 24.)));
        alert.setAccessoryView(Some(&input));
        alert.window().setInitialFirstResponder(Some(&input));
        input
    });
    let keep = alert.clone();
    let block = RcBlock::new(move |answer: NSModalResponse| {
        let _ = &keep;
        done((answer - NSAlertFirstButtonReturn).max(0) as usize, input.as_ref().map(|i| i.stringValue().to_string()).unwrap_or_default());
    });
    alert.beginSheetModalForWindow_completionHandler(&over, Some(&block));
}

/// Asks where to save a file. Nothing means that the person changed their mind.
pub fn save_as(main: Main, over: Option<Retained<NSWindow>>, name: &str, folder: Option<&Path>, done: impl Fn(Option<PathBuf>) + 'static) {
    let Some(over) = over.or_else(|| front(main)) else { return done(None) };
    let panel = NSSavePanel::savePanel(main);
    panel.setNameFieldStringValue(&NSString::from_str(name));
    panel.setCanCreateDirectories(true);
    if let Some(folder) = folder {
        panel.setDirectoryURL(Some(&NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&folder.to_string_lossy()), true)));
    }
    let from = panel.clone();
    let block = RcBlock::new(move |answer: NSModalResponse| {
        let path = (answer == NSModalResponseOK).then(|| from.URL()).flatten().and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string()));
        done(path);
    });
    panel.beginSheetModalForWindow_completionHandler(&over, &block);
}

/// Asks for a folder. Nothing means that the person changed their mind.
pub fn choose_folder(main: Main, over: Option<Retained<NSWindow>>, folder: Option<&Path>, done: impl Fn(Option<PathBuf>) + 'static) {
    let Some(over) = over.or_else(|| front(main)) else { return done(None) };
    let panel = NSOpenPanel::openPanel(main);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setCanCreateDirectories(true);
    if let Some(folder) = folder {
        panel.setDirectoryURL(Some(&NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&folder.to_string_lossy()), true)));
    }
    let from = panel.clone();
    let block = RcBlock::new(move |answer: NSModalResponse| {
        let path = (answer == NSModalResponseOK).then(|| from.URLs().firstObject()).flatten().and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string()));
        done(path);
    });
    panel.beginSheetModalForWindow_completionHandler(&over, &block);
}

/// Files for a page's file field.
pub(super) fn files(main: Main, over: Option<Retained<NSWindow>>, many: bool, folders: bool, done: impl Fn(Option<Retained<NSArray<NSURL>>>) + 'static) {
    let Some(over) = over.or_else(|| front(main)) else { return done(None) };
    let panel = NSOpenPanel::openPanel(main);
    panel.setAllowsMultipleSelection(many);
    panel.setCanChooseDirectories(folders);
    panel.setCanChooseFiles(!folders);
    let from = panel.clone();
    let block = RcBlock::new(move |answer: NSModalResponse| done((answer == NSModalResponseOK).then(|| from.URLs())));
    panel.beginSheetModalForWindow_completionHandler(&over, &block);
}
