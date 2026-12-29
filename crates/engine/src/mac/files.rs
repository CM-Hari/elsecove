//! Files that pages save. A download goes on when its page is closed, so it is kept here and not with the page.
use super::Main;
use crate::common::Saving;
use block2::{DynBlock, RcBlock};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject};
use objc2_foundation::{NSData, NSError, NSObject, NSObjectProtocol, NSString, NSURL, NSURLResponse};
use objc2_web_kit::{WKDownload, WKDownloadDelegate};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

/// A page wants to save a file. Say where, or it is given up.
pub struct Wish {
    pub name: String,
    pub address: String,
    where_to: RcBlock<dyn Fn(*mut NSURL)>,
    path: Rc<RefCell<Option<PathBuf>>>,
    answered: bool,
}

impl Wish {
    /// A file that is already there is replaced: the person was asked about that.
    pub fn save(mut self, to: &Path) {
        if to.is_file() {
            let _ = std::fs::remove_file(to);
        }
        self.path.replace(Some(to.into()));
        let to = NSURL::fileURLWithPath(&NSString::from_str(&to.to_string_lossy()));
        self.answered = true;
        self.where_to.call((Retained::as_ptr(&to).cast_mut(),));
    }
}

impl Drop for Wish {
    fn drop(&mut self) {
        if !self.answered {
            self.where_to.call((std::ptr::null_mut(),));
        }
    }
}

type Heard = Rc<dyn Fn(Saving)>;

struct Ivars {
    heard: Heard,
    path: Rc<RefCell<Option<PathBuf>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Carrier;

    unsafe impl NSObjectProtocol for Carrier {}

    unsafe impl WKDownloadDelegate for Carrier {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        unsafe fn where_to(&self, download: &WKDownload, _: &NSURLResponse, name: &NSString, done: &DynBlock<dyn Fn(*mut NSURL)>) {
            let address = unsafe { download.originalRequest() }.and_then(|r| r.URL()).and_then(|u| u.absoluteString()).map(|s| s.to_string());
            let wish =
                Wish { name: name.to_string(), address: address.unwrap_or_default(), where_to: done.copy(), path: self.ivars().path.clone(), answered: false };
            self.tell(Saving::Wish(wish));
        }

        #[unsafe(method(downloadDidFinish:))]
        unsafe fn finished(&self, download: &WKDownload) {
            self.end(download, String::new());
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        unsafe fn failed(&self, download: &WKDownload, error: &NSError, _: Option<&NSData>) {
            self.end(download, error.localizedDescription().to_string());
        }
    }
);

thread_local! { static ALL: RefCell<Vec<(Retained<WKDownload>, Retained<Carrier>)>> = const { RefCell::new(Vec::new()) }; }

impl Carrier {
    fn tell(&self, what: Saving) {
        let (heard, what) = (self.ivars().heard.clone(), RefCell::new(Some(what)));
        super::run::soon(self.mtm(), move |_| {
            if let Some(what) = what.take() {
                heard(what);
            }
        });
    }

    fn end(&self, download: &WKDownload, why: String) {
        // One without a place was given up on purpose.
        if let Some(path) = self.ivars().path.take() {
            self.tell(Saving::Done { path, why });
        }
        let at = std::ptr::from_ref(download);
        let old: Vec<_> = ALL.with_borrow_mut(|all| all.extract_if(.., |d| std::ptr::eq(Retained::as_ptr(&d.0), at)).collect());
        super::run::soon(self.mtm(), move |_| drop(old));
    }
}

pub(super) fn carry(main: Main, download: &WKDownload, heard: Heard) {
    let carrier = Carrier::alloc(main).set_ivars(Ivars { heard, path: Rc::default() });
    let carrier: Retained<Carrier> = unsafe { msg_send![super(carrier), init] };
    unsafe { download.setDelegate(Some(ProtocolObject::from_ref(&*carrier))) };
    if let Some(download) = unsafe { Retained::retain(std::ptr::from_ref(download).cast_mut()) } {
        ALL.with_borrow_mut(|all| all.push((download, carrier)));
    }
}
