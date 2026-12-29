//! Files that pages save. A download goes on when its page is closed, so it is kept here and not with the page.
use super::{Main, run::soon};
use crate::common::Saving;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};
use webkit6::Download;

/// A page wants to save a file. Say where, or it is given up.
pub struct Wish {
    pub name: String,
    pub address: String,
    download: Download,
    path: Rc<RefCell<Option<PathBuf>>>,
    answered: bool,
}

impl Wish {
    /// A file that is already there is replaced: the person was asked about that.
    pub fn save(mut self, to: &Path) {
        self.path.replace(Some(to.into()));
        self.answered = true;
        self.download.set_allow_overwrite(true);
        self.download.set_destination(&to.to_string_lossy());
    }
}

impl Drop for Wish {
    fn drop(&mut self) {
        if !self.answered {
            self.download.cancel();
        }
    }
}

type Heard = Rc<dyn Fn(Saving)>;

thread_local! { static ALL: RefCell<Vec<Download>> = const { RefCell::new(Vec::new()) }; }

pub(super) fn carry(main: Main, download: &Download, heard: Heard) {
    if ALL.with_borrow(|all| all.contains(download)) {
        return;
    }
    ALL.with_borrow_mut(|all| all.push(download.clone()));
    let path: Rc<RefCell<Option<PathBuf>>> = Rc::default();
    let tell: Rc<dyn Fn(Saving)> = Rc::new(move |what| {
        let heard = heard.clone();
        soon(main, move |_| heard(what));
    });
    let (say, place) = (tell.clone(), path.clone());
    download.connect_decide_destination(move |d, name| {
        let address = d.request().and_then(|r| r.uri()).map(|u| u.to_string()).unwrap_or_default();
        say(Saving::Wish(Wish { name: name.into(), address, download: d.clone(), path: place.clone(), answered: false }));
        true
    });
    let why: Rc<RefCell<String>> = Rc::default();
    let words = why.clone();
    download.connect_failed(move |_, e| {
        words.replace(e.message().into());
    });
    // It is told at the end of every one, also after a failure.
    download.connect_finished(move |d| {
        // One without a place was given up on purpose.
        if let Some(path) = path.take() {
            tell(Saving::Done { path, why: why.take() });
        }
        ALL.with_borrow_mut(|all| all.retain(|x| x != d));
    });
}
