//! Hears what a script of ours tells from inside a page. The script itself runs in the page's own world, because only there it sees what the page's scripts do.
//! It passes its words on to a second one in a world of its own, and only that one has a way to the app. So a page finds nothing here that Safari does not have.
use super::{Main, hands::own_world, page::Listener, view::Reply};
use crate::common::{MOST, Teller};
use block2::DynBlock;
use objc2::{
    MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString, ns_string};
use objc2_web_kit::{WKContentWorld, WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController, WKUserScript, WKUserScriptInjectionTime};

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Ears;

    unsafe impl NSObjectProtocol for Ears {}

    unsafe impl WKScriptMessageHandlerWithReply for Ears {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        unsafe fn heard(&self, _: &WKUserContentController, message: &WKScriptMessage, done: &DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>) {
            let reply = Reply::new(done);
            // A window that a page opened shares its ears, so the message says which page it is.
            let listener = unsafe { message.webView().and_then(|w| w.navigationDelegate()) };
            let Some(listener) = listener.as_ref().and_then(|l| AsRef::<AnyObject>::as_ref(&**l).downcast_ref::<Listener>()) else { return };
            if let Ok(text) = unsafe { message.body() }.downcast::<NSString>()
                && text.length() <= MOST
            {
                listener.told(text.to_string(), reply);
            }
        }
    }
);

pub(super) fn attach(main: Main, control: &WKUserContentController, teller: Teller) {
    let ears: Retained<Ears> = unsafe { msg_send![Ears::alloc(main), init] };
    unsafe { control.addScriptMessageHandlerWithReply_contentWorld_name(ProtocolObject::from_ref(&*ears), &own_world(main), ns_string!("own")) };
    tells(main, control, teller);
}

/// Only the scripts of the above, for when all scripts were taken away.
pub(super) fn tells(main: Main, control: &WKUserContentController, teller: Teller) {
    let own = own_world(main);
    unsafe {
        for (text, world) in [(teller.between, own), (teller.inside, WKContentWorld::pageWorld(main))] {
            control.addUserScript(&WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(main),
                &NSString::from_str(text),
                WKUserScriptInjectionTime::AtDocumentStart,
                false,
                &world,
            ));
        }
    }
}
