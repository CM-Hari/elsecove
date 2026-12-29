//! For pages of your own spaces, whose localhost is this Mac. WebKit goes there itself for https and WebSockets, and what is encrypted nobody can look into.
//! So these rules inside WebKit say which page may call what: things as close to home as itself, or further away.
use crate::common::here_host;
use objc2::{
    ClassType, Encoding, RefEncode, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_foundation::{NSString, NSURLAuthenticationChallenge, NSURLCredential};

/// What macOS calls a certificate that it is asked about.
#[repr(C)]
struct SecTrust {
    _private: [u8; 0],
}

unsafe impl RefEncode for SecTrust {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__SecTrust", &[]));
}

/// Apps on this Mac make their own certificates, and nobody else can answer for this Mac. Everywhere else macOS decides.
pub fn accepted(challenge: &NSURLAuthenticationChallenge) -> Option<Retained<NSURLCredential>> {
    // WebKit hands over a stand-in that passes on what it does not know itself. `performSelector:` is one of the few things it does know.
    fn get(of: &AnyObject, name: Sel) -> *mut AnyObject {
        unsafe { msg_send![of, performSelector: name] }
    }
    let space = unsafe { Retained::retain(get(challenge, sel!(protectionSpace))) }?;
    let text = |name| unsafe { Retained::retain(get(&space, name)) }.and_then(|s| s.downcast::<NSString>().ok()).map(|s| s.to_string()).unwrap_or_default();
    if text(sel!(authenticationMethod)) != "NSURLAuthenticationMethodServerTrust" || !here_host(&text(sel!(host))) {
        return None;
    }
    let trust = get(&space, sel!(serverTrust)).cast::<SecTrust>();
    if trust.is_null() { None } else { unsafe { msg_send![NSURLCredential::class(), credentialForTrust: trust] } }
}
