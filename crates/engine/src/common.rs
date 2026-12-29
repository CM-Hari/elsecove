//! What the parts for each system have in common: the words in which the app and a system talk about windows, pages and menus.
use crate::{Fence, Main, Profile, Reply, Touched, View};
use std::{borrow::Cow, net::IpAddr, path::PathBuf, rc::Rc};

/// A place in the window, measured from its top left corner.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub struct Look<'a> {
    pub title: &'a str,
    pub width: f64,
    pub height: f64,
    pub least: (f64, f64),
    /// Where the Mac's own buttons sit.
    pub buttons: (f64, f64),
}

/// What happens to the window. It always arrives on a later turn of the main loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happened {
    Resized,
    Moved,
    Focused,
    Blurred,
    Full(bool),
    Closed,
}

/// One of the Mac's screens. Places on it count from the top left of the first one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    pub id: u32,
    /// Without the menu bar and the Dock.
    pub area: Place,
    /// Points to a millimetre, if the screen says how big it is.
    pub per: Option<f64>,
}

/// Things the Mac does by itself for whatever has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    About,
    Hide,
    HideOthers,
    ShowAll,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    FullScreen,
    Minimize,
    Zoom,
}

pub struct Item {
    pub label: String,
    /// Such as "shift+cmd+t". Empty for none.
    pub key: &'static str,
    pub does: Does,
    pub on: bool,
    pub ticked: bool,
    /// Its key works, but it is not shown.
    pub hidden: bool,
}

pub enum Does {
    Line,
    Role(Role),
    Call(Rc<dyn Fn()>),
    Open(Vec<Item>),
    /// What other programs offer to do with the selected text. The Mac fills it.
    Services,
}

impl Item {
    pub fn line() -> Self {
        Self::with("", "", Does::Line)
    }

    pub fn role(label: &str, role: Role) -> Self {
        Self::with(label, "", Does::Role(role))
    }

    pub fn call(label: &str, key: &'static str, f: impl Fn() + 'static) -> Self {
        Self::with(label, key, Does::Call(Rc::new(f)))
    }

    pub fn open(label: &str, items: Vec<Item>) -> Self {
        Self::with(label, "", Does::Open(items))
    }

    pub fn services() -> Self {
        Self::with("Services", "", Does::Services)
    }

    pub fn ticked(mut self, yes: bool) -> Self {
        self.ticked = yes;
        self
    }

    pub fn on(mut self, yes: bool) -> Self {
        self.on = yes;
        self
    }

    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    fn with(label: &str, key: &'static str, does: Does) -> Self {
        Self { label: label.into(), key, does, on: true, ticked: false, hidden: false }
    }
}

/// A question with buttons. The first one is on the right and is the usual answer.
pub struct Question<'a> {
    pub text: &'a str,
    pub detail: &'a str,
    pub buttons: &'a [&'a str],
    /// The button for the Return key.
    pub usual: usize,
    /// The button for the Escape key.
    pub escape: usize,
    pub warning: bool,
}

pub struct File {
    pub kind: &'static str,
    pub bytes: Cow<'static, [u8]>,
}

pub type Beside = Rc<dyn Fn(&str, &str) -> Option<File>>;

/// Gives the file for a path such as `index.html`, or nothing.
pub type Files = Rc<dyn Fn(&str) -> Option<File>>;

/// Nothing from outside the app, whatever the page itself says.
pub(crate) const INSIDE: &str = "default-src app: data: blob: 'unsafe-inline' 'unsafe-eval'; form-action 'none'";

/// What one of the app's own pages is made of.
#[derive(Clone)]
pub struct Own {
    /// The page is app://<host>/index.html
    pub host: &'static str,
    /// Runs before the page's own scripts.
    pub script: Cow<'static, str>,
    /// Gives the file for a path such as `style.css`, or nothing.
    pub files: Files,
    /// Pictures of another host that this page may show, by host and path.
    pub beside: Option<Beside>,
    /// Another host whose pages this page may show in a frame. They are strangers to it, and get no bridge. Not on Linux, where nobody says which frame a message comes from.
    pub frame: Option<(&'static str, Files)>,
    /// Hears what the page asks. The answer may be given later.
    pub heard: Rc<dyn Fn(String, Reply)>,
}

/// What a page that is made of this file may do. Pictures, sound and films can come from anywhere, and a picture can hold scripts, so by themselves they may do nothing.
pub(crate) fn inside(kind: &str) -> &'static str {
    let media = ["image/", "audio/", "video/"].iter().any(|k| kind.starts_with(k));
    if media { "default-src 'none'; style-src 'unsafe-inline'; sandbox" } else { INSIDE }
}

/// The part of a file that a player asks for: from the first number up to the second.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn part(range: &str, size: usize) -> Option<(usize, usize)> {
    let (from, to) = range.strip_prefix("bytes=")?.split_once('-')?;
    let (from, to) = match (from.parse::<usize>(), to.parse::<usize>()) {
        (Ok(from), Ok(to)) => (from, to.saturating_add(1).min(size)),
        (Ok(from), Err(_)) if to.is_empty() => (from, size),
        (Err(_), Ok(last)) if from.is_empty() => (size.saturating_sub(last), size),
        _ => return None,
    };
    (from < to).then_some((from, to))
}

/// For a WebKit without the switches for direct connections. It does not reach into workers, so it is only the second best.
pub(crate) const NO_CALLS: &str = "for (const k of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'WebTransport']) delete globalThis[k];";

/// The longest message that is read.
pub(crate) const MOST: usize = 15_000_000;

/// What runs in every frame of a page to tell the app something.
#[derive(Clone, Copy)]
pub struct Teller<'a> {
    /// In the page's own world.
    pub inside: &'a str,
    /// In a world of its own, with `webkit.messageHandlers.own`.
    pub between: &'a str,
}

/// How a page is opened.
pub struct Site<'a> {
    pub profile: &'a Profile,
    /// Runs in every frame before the page's own scripts.
    pub script: Option<&'a str>,
    /// Tells the app about the page. Its words come as `Said::Told`.
    pub teller: Option<Teller<'a>>,
    /// For pages of a server.
    pub guard: Option<Guard>,
    /// For pages of your own spaces: what they may call on this Mac and around it.
    pub own: Option<Fence>,
    /// Where pages may go by themselves.
    pub may: May,
    /// May pages connect to others directly, as video calls do? That goes around every proxy, so a site would learn the address of this computer.
    pub calls: bool,
}

/// Keeps pages of a server away from this Mac's own localhost.
#[derive(Clone)]
pub struct Guard {
    /// A header and its value that the proxy puts on every answer. A localhost page without it did not come through the proxy, and is refused.
    pub mark: (String, String),
    pub fence: Fence,
}

/// Ports that browsers never open, because other kinds of programs would read a request as their own language.
pub const UNSAFE: [u16; 83] = [
    0, 1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102, 103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135,
    137, 139, 143, 161, 179, 389, 427, 465, 512, 513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990, 993, 995, 1719, 1720,
    1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668, 6669, 6679, 6697, 10080,
];

pub(crate) fn here_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    let host = host.trim_start_matches('[').trim_end_matches(']').trim_end_matches('.');
    host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.to_canonical().is_loopback() || ip.to_canonical().is_unspecified())
}

/// What a page tells. It always arrives on a later turn of the main loop, never in the middle of a call.
pub enum Said {
    /// Its title, address or progress is different now. Ask the view for them.
    Changed,
    /// Another address has been let through and is on its way.
    Going {
        address: String,
    },
    /// Another page has taken the place of the last one.
    Came,
    Finished,
    Failed {
        address: String,
        code: isize,
        words: String,
    },
    /// Its process ended by itself.
    Crashed,
    /// It closed its own window.
    Closed,
    /// It opened another window, and this is the page in it.
    Window(View),
    /// It wants to go to an address that it may not open by itself, in this window or in a new one.
    Wants {
        address: String,
        by: String,
        fresh: bool,
        why: No,
    },
    /// The person asked for the menu of something on the page.
    Menu(Touched),
    /// What `find` found: which one is shown, and how many there are.
    Found {
        at: usize,
        of: usize,
    },
    /// An icon of the site, as it came. The first one in the page's own list has the lowest number.
    Icon {
        nth: usize,
        bytes: Vec<u8>,
    },
    File(Saving),
    /// An error, or only a warning, that it wrote to its console or did not catch.
    Log {
        bad: bool,
        text: String,
    },
    /// Words of the teller, which waits for the answer. A page could have made them up.
    Told {
        text: String,
        reply: Reply,
    },
}

/// A page, or a link in it, asks to open an address.
#[derive(Default, Clone, Copy)]
pub struct Trip<'a> {
    pub address: &'a str,
    /// The host of the page that asks, or of the address that sends on to this one. Empty when there is none.
    pub by: &'a str,
    pub window: bool,
    /// A click or a key of the person led to it.
    pub clicked: bool,
    /// The app itself opens it.
    pub sent: bool,
    /// A page that was here before comes back, or this one is loaded again. That can be the person's wish or the page's.
    pub again: bool,
    /// The address before this one, which had been let through, sends on to it.
    pub next: bool,
    /// Only a frame inside the page goes there.
    pub frame: bool,
    /// It only asks for something, and hands nothing over.
    pub get: bool,
}

/// Why it may not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    /// Closer to home than the page is. The person can say yes.
    Closer,
    /// A window that nobody clicked for. The person can say yes.
    Unasked,
    /// Not a kind of address that opens here.
    Never,
}

/// Decides at once, on the main thread.
pub type May = Rc<dyn Fn(&Trip) -> Result<(), No>>;

pub(crate) const SECURE: &str = "Secure pages (https) of a server\u{2019}s localhost cannot be opened yet. Try http instead.";
pub(crate) const SMALL: &str = "
  const b = new Blob([Uint8Array.from(atob(data), c => c.charCodeAt(0))], { type }), c = new OffscreenCanvas(32, 32), g = c.getContext('2d'); let i, u;
  try { i = await createImageBitmap(b, { resizeWidth: 32, resizeHeight: 32, resizeQuality: 'high' }); }
  catch { for (const at of [u = URL.createObjectURL(b), `data:${type};base64,${data}`]) try { i = new Image(32, 32); i.src = at; await i.decode(); break; } catch { i = null; } }
  g.drawImage(i, 0, 0, 32, 32); if (u) URL.revokeObjectURL(u);
  return btoa(String.fromCharCode(...new Uint8Array(await (await c.convertToBlob({ type: 'image/png' })).arrayBuffer())));";

/// What the person does on the pane. Places are in the page's own pixels.
#[derive(Clone, Copy, Debug)]
pub enum Touch {
    Move(f64, f64),
    Press(f64, f64),
    Leave,
    Escape,
}

/// A part of the page: its place, and how thick its border and padding are, from the top and with the clock.
#[derive(Clone, Default)]
pub struct Part {
    pub at: Place,
    pub border: [f64; 4],
    pub padding: [f64; 4],
    /// Fills it in and names it. Without this there is only a line around it, so its own colours stay as they are.
    pub label: Option<String>,
}

/// How a page is made to believe it is on this device.
pub struct Dress<'a> {
    pub agent: &'a str,
    pub dark: bool,
    /// Runs in every page before its own scripts and can be seen by them.
    pub open: &'a [&'a str],
    /// Runs beside the page, where it cannot see it.
    pub beside: &'a [&'a str],
    pub teller: Option<super::Teller<'a>>,
}

pub struct Fetched {
    pub status: u16,
    pub kind: String,
    pub body: Vec<u8>,
}

pub enum Saving {
    Wish(crate::Wish),
    /// The end of one that had a place. An empty reason means that it is there.
    Done {
        path: PathBuf,
        why: String,
    },
}

/// Something that belongs to the main thread, carried by other threads that cannot open it.
pub struct Pinned<T>(T);

// Only `get` reaches the inside, and it asks for proof of being on the main thread. It is never dropped elsewhere, because only things that are never dropped may be put in.
unsafe impl<T> Send for Pinned<&'static T> {}
unsafe impl<T> Sync for Pinned<&'static T> {}

impl<T> Pinned<&'static T> {
    pub fn new(_: Main, inside: &'static T) -> Self {
        Self(inside)
    }

    pub fn get(&self, _: Main) -> &'static T {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_a_file() {
        for (said, want) in [
            ("bytes=0-1", Some((0, 2))),
            ("bytes=5-", Some((5, 10))),
            ("bytes=5-99", Some((5, 10))),
            ("bytes=-3", Some((7, 10))),
            ("bytes=-30", Some((0, 10))),
            ("bytes=10-", None),
            ("bytes=6-5", None),
            ("bytes=-", None),
            ("bytes=0-1,4-5", None),
            ("lines=0-1", None),
        ] {
            assert_eq!(part(said, 10), want, "{said}");
        }
    }

    #[test]
    fn media_may_do_nothing() {
        assert!(inside("image/svg+xml").contains("sandbox") && inside("video/mp4").contains("'none'") && !inside("text/html").contains("sandbox"));
    }
}
