//! Developer tools: WebKit's own Web Inspector, in a place of the app's choosing.
use super::{
    Main, View, soon,
    view::{ask, picture},
};
use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView, NSViewFrameDidChangeNotification};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObject};
use objc2_web_kit::WKWebView;
use std::{cell::RefCell, ptr::NonNull};

/// Something with a place in the window.
pub trait Layer {
    /// All of it.
    fn outer(&self) -> &NSView;
    /// Always the same for the same one, wherever the app keeps it.
    fn id(&self) -> usize {
        std::ptr::from_ref(self.outer()) as usize
    }

    /// The part that takes the keyboard.
    fn inner(&self) -> Option<Retained<NSView>>;

    /// Its place in the window has been set.
    fn placed(&self) {}

    fn hide(&self, yes: bool) {
        self.outer().setHidden(yes);
    }

    fn round(&self, radius: f64) {
        self.outer().setWantsLayer(true);
        if let Some(layer) = self.outer().layer() {
            layer.setCornerRadius(radius);
            layer.setMasksToBounds(radius > 0.);
        }
    }
}

/// What is needed to put the tools back: the view they dock next to, and WebKit's inspector.
type Way = (Retained<NSView>, Retained<NSObject>);

define_class!(
    // The place of the tools. WebKit takes them out of it when they come to the front, as at a breakpoint, if their page is in another window.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Option<Way>>]
    struct Place;

    impl Place {
        #[unsafe(method(willRemoveSubview:))]
        fn will_remove(&self, view: &NSView) {
            let _: () = unsafe { msg_send![super(self), willRemoveSubview: view] };
            let Some((stand, inspector)) = self.ivars().borrow().clone() else { return };
            if std::ptr::eq(view, &*stand) {
                return;
            }
            let (view, outer) = (view.retain(), self.retain());
            soon(self.mtm(), move |_| {
                if outer.ivars().borrow().is_some() {
                    dock(&view, &outer, &stand, &inspector);
                }
            });
        }
    }
);

/// The open tools of one page. They close when this is dropped.
pub struct Tools {
    outer: Retained<Place>,
    /// WebKit docks the tools next to this empty view, where it would otherwise use the page itself. It keeps its size, so WebKit never moves the tools again.
    stand: Retained<NSView>,
    inspector: Retained<NSObject>,
    /// Hears when WebKit gives the tools another size.
    watcher: RefCell<Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>>,
}

/// Large enough that WebKit agrees to dock.
const ROOM: CGRect = CGRect::new(CGPoint::new(0., 0.), CGSize::new(1200., 900.));

impl View {
    /// Opens the developer tools of this page. `None` when this version of WebKit does not offer the way we do it.
    pub fn tools(&self, main: Main) -> Option<Tools> {
        let has = |o: &AnyObject, s| o.class().responds_to(s);
        if !has(&self.web, sel!(_inspector)) || !has(&self.web, sel!(_setInspectorAttachmentView:)) {
            return None;
        }
        let inspector: Option<Retained<NSObject>> = unsafe { msg_send![&*self.web, _inspector] };
        let inspector = inspector.filter(|i| [sel!(attach), sel!(show), sel!(close)].into_iter().all(|s| i.respondsToSelector(s)))?;
        let stand = NSView::initWithFrame(NSView::alloc(main), ROOM);
        let outer: Retained<Place> = unsafe { msg_send![super(Place::alloc(main).set_ivars(RefCell::default())), initWithFrame: ROOM] };
        outer.ivars().replace(Some((stand.clone(), inspector.clone())));
        outer.addSubview(&stand);
        // While they open, WebKit wants them in the window of their page. Elsewhere they would come up in a window of their own.
        outer.setHidden(true);
        if let Some(place) = self.web.window().and_then(|w| w.contentView()) {
            place.addSubview(&outer);
        }
        unsafe {
            let _: () = msg_send![&*self.web, _setInspectorAttachmentView: &*stand];
            let _: () = msg_send![&*inspector, attach];
            let _: () = msg_send![&*inspector, show];
        }
        Some(Tools { outer, stand, inspector, watcher: RefCell::new(None) })
    }
}

impl Tools {
    /// Asks whether they are there and ready to be seen, and hides the buttons that would take them out of their place.
    pub fn ready(&self, done: impl Fn(bool) + 'static) {
        const DRESS: &str = "(() => {
            if (typeof WI === 'undefined' || !WI._undockTabBarButton || !document.querySelector('.tab-bar .item.undock')) return false;
            if (!document.getElementById('in-place')) {
                const style = document.head.appendChild(document.createElement('style')); style.id = 'in-place';
                style.textContent = '.tab-bar .item:is(.dock-close, .dock-left, .dock-bottom, .dock-right, .undock), #docked-resizer { display: none !important; }';
                if (WI._togglePreviousDockConfigurationKeyboardShortcut) WI._togglePreviousDockConfigurationKeyboardShortcut.disabled = true;
            }
            return true;
        })()";
        self.dock();
        self.ask(DRESS, move |answer| done(answer.is_ok_and(|a| a == "true")));
    }

    /// Takes them back from a window of their own.
    fn dock(&self) {
        if self.inner().is_some() || !self.inspector.respondsToSelector(sel!(inspectorWebView)) {
            return;
        }
        let view: Option<Retained<NSView>> = unsafe { msg_send![&*self.inspector, inspectorWebView] };
        if let Some(view) = view.filter(|v| v.window().is_some()) {
            dock(&view, &self.outer, &self.stand, &self.inspector);
        }
    }

    /// Runs a script in the tools' own page.
    pub fn ask(&self, text: &str, done: impl Fn(Result<String, String>) + 'static) {
        match self.inner().and_then(|v| v.downcast::<WKWebView>().ok()) {
            Some(web) => ask(&web, text, done),
            None => done(Err("not there".into())),
        }
    }

    /// A PNG of the tools, for tests.
    pub fn picture(&self, done: impl Fn(Option<Vec<u8>>) + 'static) {
        match self.inner().and_then(|v| v.downcast::<WKWebView>().ok()) {
            Some(web) => picture(&web, done),
            None => done(None),
        }
    }
}

impl Layer for Tools {
    fn outer(&self) -> &NSView {
        &self.outer
    }

    fn placed(&self) {
        let Some(view) = self.inner() else { return };
        self.stand.setHidden(true);
        fit(&view, &self.outer);
        if self.watcher.borrow().is_some() {
            return;
        }
        view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        view.setPostsFrameChangedNotifications(true);
        // WebKit sizes them again some time after they open, for a place below the page. This puts it right at once.
        let (inner, outer) = (view.clone(), self.outer.clone());
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            if is_in(&inner, &outer) {
                fit(&inner, &outer);
            }
        });
        let watcher = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(NSViewFrameDidChangeNotification), Some(&view), None, &block)
        };
        self.watcher.replace(Some(watcher));
    }

    fn inner(&self) -> Option<Retained<NSView>> {
        self.outer.subviews().iter().find(|v| !std::ptr::eq(&**v, &*self.stand))
    }
}

fn is_in(view: &NSView, outer: &NSView) -> bool {
    unsafe { view.superview() }.is_some_and(|v| std::ptr::eq(&*v, outer))
}

fn dock(view: &NSView, outer: &NSView, stand: &NSView, inspector: &NSObject) {
    // Tools that have been closed are in no window.
    if is_in(view, outer) || view.window().is_none() {
        return;
    }
    stand.setHidden(false);
    stand.setFrame(ROOM);
    let _: () = unsafe { msg_send![inspector, attach] };
    stand.setHidden(true);
    fit(view, outer);
}

fn fit(view: &NSView, outer: &NSView) {
    if view.frame() != outer.bounds() {
        view.setFrame(outer.bounds());
    }
}

impl Drop for Tools {
    fn drop(&mut self) {
        self.outer.ivars().take();
        if let Some(watcher) = self.watcher.take() {
            unsafe { NSNotificationCenter::defaultCenter().removeObserver(watcher.as_ref()) };
        }
        let _: () = unsafe { msg_send![&*self.inspector, close] };
        self.outer.removeFromSuperview();
    }
}
