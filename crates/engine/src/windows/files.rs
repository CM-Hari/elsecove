//! Files that pages save. A download goes on when its page is closed, so the page stays out of sight until it has ended.
use super::{Main, run::soon, run::text, web::Web};
use crate::common::Saving;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT, COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, ICoreWebView2Deferral, ICoreWebView2DownloadOperation, ICoreWebView2DownloadStartingEventArgs,
    },
    StateChangedEventHandler,
};
use windows::core::HSTRING;

type Heard = Rc<dyn Fn(Saving)>;

/// A page wants to save a file. Say where, or it is given up.
pub struct Wish {
    pub name: String,
    pub address: String,
    args: ICoreWebView2DownloadStartingEventArgs,
    wait: ICoreWebView2Deferral,
    path: Rc<RefCell<Option<PathBuf>>>,
    /// The page waits for the end of its downloads, and one that is given up here may never tell of an end.
    end: Rc<dyn Fn()>,
    answered: bool,
}

impl Wish {
    /// A file that is already there is replaced: the person was asked about that.
    pub fn save(mut self, to: &Path) {
        self.path.replace(Some(to.into()));
        self.answered = true;
        unsafe {
            let _ = self.args.SetResultFilePath(&HSTRING::from(to));
            let _ = self.wait.Complete();
        }
    }
}

impl Drop for Wish {
    fn drop(&mut self) {
        if !self.answered {
            unsafe {
                let _ = self.args.SetCancel(true);
                let _ = self.wait.Complete();
            }
            (self.end)();
        }
    }
}

fn why(reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> &'static str {
    match reason {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => "The file could not be written there",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "The disk is full",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT => "The connection was lost",
        _ => "The file could not be loaded",
    }
}

/// A download has started. The page it belongs to tells of it.
pub(super) fn carry(main: Main, web: &Rc<Web>, args: &ICoreWebView2DownloadStartingEventArgs, heard: Heard) -> windows::core::Result<()> {
    unsafe {
        let (download, wait) = (args.DownloadOperation()?, args.GetDeferral()?);
        args.SetHandled(true)?;
        let path: Rc<RefCell<Option<PathBuf>>> = Rc::default();
        let tell = move |what| {
            let heard = heard.clone();
            soon(main, move |_| heard(what));
        };
        web.saving.set(web.saving.get() + 1);
        let (over, keep) = (Cell::new(false), Rc::downgrade(web));
        let end: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(web) = keep.upgrade().filter(|_| !over.replace(true)) {
                web.saved();
            }
        });
        let (ended, place, say) = (end.clone(), path.clone(), tell.clone());
        let mut token = 0;
        download.add_StateChanged(
            &StateChangedEventHandler::create(Box::new(move |download: Option<ICoreWebView2DownloadOperation>, _| {
                let (Some(download), mut state) = (download, COREWEBVIEW2_DOWNLOAD_STATE::default()) else { return Ok(()) };
                download.State(&mut state)?;
                if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                    return Ok(());
                }
                let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                let _ = download.InterruptReason(&mut reason);
                let words = if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED { "" } else { why(reason) };
                // One without a place was given up on purpose.
                if let Some(path) = place.take() {
                    say(Saving::Done { path, why: words.into() });
                }
                ended();
                Ok(())
            })),
            &mut token,
        )?;
        let usual = PathBuf::from(text(|t| args.ResultFilePath(t)));
        let name = usual.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        tell(Saving::Wish(Wish { name, address: text(|t| download.Uri(t)), args: args.clone(), wait, path, end, answered: false }));
    }
    Ok(())
}
