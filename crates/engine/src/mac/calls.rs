//! The calls of WebKit that Apple does not document. Each is looked for before it is used, and this list says early which are gone.

use objc2::runtime::{AnyClass, Sel};
use objc2::sel;
use std::ffi::CStr;

struct Call {
    class: &'static CStr,
    /// Whether the class itself answers it, and not what is made of it.
    of_class: bool,
    name: Sel,
    /// What does not work without it.
    without: &'static str,
}

fn calls() -> Vec<Call> {
    let to = |class, without, names: &[Sel]| names.iter().map(|n| Call { class, of_class: false, name: *n, without }).collect::<Vec<_>>();
    let mut all = to(
        c"_WKWebsiteDataStoreConfiguration",
        "pages of a server",
        &[sel!(initWithIdentifier:), sel!(initNonPersistentConfiguration), sel!(setProxyConfiguration:)],
    );
    all.extend(to(c"WKWebsiteDataStore", "pages of a server", &[sel!(_initWithConfiguration:), sel!(_networkProcessIdentifier)]));
    all.extend(to(c"WKWebView", "developer tools", &[sel!(_inspector), sel!(_setInspectorAttachmentView:)]));
    all.extend(to(c"_WKInspector", "developer tools", &[sel!(attach), sel!(show), sel!(close), sel!(inspectorWebView)]));
    all.extend(to(c"WKWebView", "find in page", &[sel!(_findString:options:maxCount:), sel!(_hideFindUI), sel!(_setFindDelegate:)]));
    all.extend(to(c"WKWebView", "icons of sites", &[sel!(_setIconLoadingDelegate:)]));
    all.extend(to(c"WKWebView", "phones", &[sel!(_setOverrideDeviceScaleFactor:), sel!(_setPageMuted:), sel!(_setWindowOcclusionDetectionEnabled:)]));
    all.extend(to(c"WKWebView", "white behind a page that is still loading", &[sel!(_setBackgroundColor:)]));
    all.extend(to(c"_WKUserStyleSheet", "phones without scroll bars", &[sel!(initWithSource:forMainFrameOnly:)]));
    all.extend(to(c"WKUserContentController", "phones without scroll bars", &[sel!(_addUserStyleSheet:)]));
    all.extend(to(c"WKNavigationAction", "telling a click from a redirect", &[sel!(_isRedirect), sel!(_isUserInitiated)]));
    all.extend(to(c"WKWebView", "memory of a page", &[sel!(_webProcessIdentifier), sel!(_gpuProcessIdentifier)]));
    all.extend(to(c"WKPreferences", "newer features of the web", &[sel!(_setEnabled:forFeature:)]));
    all.push(Call { class: c"WKPreferences", of_class: true, name: sel!(_features), without: "newer features of the web" });
    all
}

/// What this version of macOS no longer has, and what does not work because of it. Empty when all is there.
pub fn missing() -> Vec<String> {
    // Loads WebKit, or none of its classes are there.
    let _ = <objc2_web_kit::WKWebView as objc2::ClassType>::class();
    let there = |c: &Call| {
        AnyClass::get(c.class).is_some_and(|k| if c.of_class { k.metaclass().instance_method(c.name).is_some() } else { k.instance_method(c.name).is_some() })
    };
    calls().iter().filter(|c| !there(c)).map(|c| format!("{} {} ({})", c.class.to_string_lossy(), c.name.name().to_string_lossy(), c.without)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_mac_has_every_call() {
        assert_eq!(missing(), Vec::<String>::new());
    }

    #[test]
    fn no_call_is_used_without_being_listed() {
        let listed: Vec<String> = calls().iter().map(|c| c.name.name().to_string_lossy().into_owned()).collect();
        let mut unknown = Vec::new();
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src/mac")).unwrap() {
            let path = file.unwrap().path();
            let text = if path.ends_with("calls.rs") { String::new() } else { std::fs::read_to_string(path).unwrap() };
            for part in text.split("sel!(_").skip(1) {
                let name = format!("_{}", part.split(')').next().unwrap());
                if !listed.contains(&name) {
                    unknown.push(name);
                }
            }
        }
        assert!(unknown.is_empty(), "{unknown:?}");
    }
}
