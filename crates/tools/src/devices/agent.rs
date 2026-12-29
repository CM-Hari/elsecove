//! What each browser says about itself.
use super::{Browser, Device, Kind, Os, suited};
use serde::Serialize;

/// Safari no longer names the real version of iOS, and Chrome on Android names neither the phone nor its version, unless a site asks
/// through client hints. These numbers need a new look a few times a year.
pub const VERSIONS: Versions = Versions { ios: "27.3", chrome: "159", build: "159.0.8154.107", checked: "2026-12-25" };

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Versions {
    pub ios: &'static str,
    pub chrome: &'static str,
    pub build: &'static str,
    /// The day someone last compared them with the real ones.
    pub checked: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Agent {
    /// The `User-Agent` header, and `navigator.platform`.
    pub ua: String,
    pub platform: &'static str,
    /// Safari's engine has none.
    pub hints: Option<Hints>,
}

/// The client hints of Chromium, under the names its developer protocol uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hints {
    pub brands: [Brand; 3],
    pub full_version_list: [Brand; 3],
    pub platform: &'static str,
    pub platform_version: String,
    pub architecture: &'static str,
    pub bitness: &'static str,
    pub model: String,
    pub mobile: bool,
    pub wow64: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Brand {
    pub brand: &'static str,
    pub version: String,
}

const KIT: &str = "AppleWebKit/605.1.15 (KHTML, like Gecko)";

pub fn agent(d: &Device, browser: Browser) -> Agent {
    let browser = suited(d, browser.id());
    if d.os == Os::Android { android(d, browser) } else { apple(d.os == Os::Ipados, browser) }
}

fn apple(pad: bool, browser: Browser) -> Agent {
    let Versions { ios, build, .. } = VERSIONS;
    if browser == Browser::Chrome {
        let (machine, os) = (if pad { "iPad; CPU OS" } else { "iPhone; CPU iPhone OS" }, ios.replacen('.', "_", 1));
        let ua = format!("Mozilla/5.0 ({machine} {os} like Mac OS X) {KIT} CriOS/{build} Mobile/15E148 Safari/604.1");
        return Agent { ua, platform: if pad { "iPad" } else { "iPhone" }, hints: None };
    }
    let end = if browser == Browser::Brave { " Brave" } else { "" };
    if pad {
        let ua = format!("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) {KIT} Version/{ios} Safari/605.1.15{end}");
        return Agent { ua, platform: "MacIntel", hints: None };
    }
    let ua = format!("Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) {KIT} Version/{ios} Mobile/15E148 Safari/604.1{end}");
    Agent { ua, platform: "iPhone", hints: None }
}

fn android(d: &Device, browser: Browser) -> Agent {
    let Versions { chrome, build, .. } = VERSIONS;
    let (desk, brave) = (d.roomy, browser == Browser::Brave); // big tablets with enough memory ask for desktop sites
    let mobile = !desk && d.kind == Kind::Phone;
    let system = if desk { "X11; Linux x86_64" } else { "Linux; Android 10; K" };
    let ua =
        format!("Mozilla/5.0 ({system}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{chrome}.0.0.0 {}Safari/537.36", if mobile { "Mobile " } else { "" });
    let list = |version: &str, odd: &str| {
        let brand = |brand, version: &str| Brand { brand, version: version.into() };
        [brand(if brave { "Brave" } else { "Google Chrome" }, version), brand("Not/A)Brand", odd), brand("Chromium", version)]
    };
    let full = if brave { format!("{chrome}.0.0.0") } else { build.into() };
    let hints = Hints {
        brands: list(chrome, "8"),
        full_version_list: list(&full, "8.0.0.0"),
        platform: if desk { "Linux" } else { "Android" },
        platform_version: if desk { String::new() } else { d.v.clone() },
        architecture: "",
        bitness: "",
        model: if desk || brave { String::new() } else { d.model.clone() },
        mobile,
        wow64: false,
    };
    Agent { ua, platform: if desk { "Linux x86_64" } else { "Linux armv81" }, hints: Some(hints) }
}
