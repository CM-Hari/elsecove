//! A clear pane over a page. It shows which part of the page is meant, and takes the mouse while you point at something, so that the page never hears of it.
use super::{Layer, Main, View};
use crate::common::{Part, Touch};
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBezierPath, NSBitmapImageFileType, NSColor, NSCursor, NSEvent, NSFont, NSFontAttributeName, NSForegroundColorAttributeName,
    NSStringDrawing, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindingRule,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSDictionary, NSObjectProtocol, NSString};
use objc2_web_kit::WKWebView;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const ESCAPE: u16 = 53;

struct Inner {
    web: Retained<WKWebView>,
    heard: Rc<dyn Fn(Touch)>,
    /// The mouse is ours.
    takes: Cell<bool>,
    part: RefCell<Option<Part>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Inner]
    struct Pane;

    unsafe impl NSObjectProtocol for Pane {}

    impl Pane {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn first(&self) -> bool {
            self.ivars().takes.get()
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method_id(hitTest:))]
        fn hit(&self, at: CGPoint) -> Option<Retained<NSView>> {
            if self.ivars().takes.get() { unsafe { msg_send![super(self), hitTest: at] } } else { None }
        }

        #[unsafe(method(mouseMoved:))]
        fn moved(&self, event: &NSEvent) {
            let (x, y) = self.spot(event);
            self.tell(Touch::Move(x, y));
        }

        #[unsafe(method(mouseDown:))]
        fn down(&self, event: &NSEvent) {
            let (x, y) = self.spot(event);
            self.tell(Touch::Press(x, y));
        }

        #[unsafe(method(mouseUp:))]
        fn up(&self, _: &NSEvent) {}

        #[unsafe(method(rightMouseDown:))]
        fn right(&self, _: &NSEvent) {}

        #[unsafe(method(mouseExited:))]
        fn left(&self, _: &NSEvent) {
            self.tell(Touch::Leave);
        }

        // The page scrolls as ever, and something else comes under the mouse.
        #[unsafe(method(scrollWheel:))]
        fn scrolled(&self, event: &NSEvent) {
            self.ivars().web.scrollWheel(event);
            let (x, y) = self.spot(event);
            self.tell(Touch::Move(x, y));
        }

        #[unsafe(method(keyDown:))]
        fn key(&self, event: &NSEvent) {
            if event.keyCode() == ESCAPE {
                self.tell(Touch::Escape);
            }
        }

        #[unsafe(method(resetCursorRects))]
        fn cursors(&self) {
            if self.ivars().takes.get() {
                self.addCursorRect_cursor(self.bounds(), &NSCursor::crosshairCursor());
            }
        }

        #[unsafe(method(drawRect:))]
        fn draw(&self, _: CGRect) {
            if let Some(part) = &*self.ivars().part.borrow() {
                self.paint(part, self.zoom());
            }
        }
    }
);

fn blue(a: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(76. / 255., 122. / 255., 1., a)
}

fn shrink(r: CGRect, by: [f64; 4], zoom: f64) -> CGRect {
    let [t, rt, b, l] = by.map(|n| n.max(0.) * zoom);
    CGRect::new(CGPoint::new(r.origin.x + l, r.origin.y + t), CGSize::new((r.size.width - l - rt).max(0.), (r.size.height - t - b).max(0.)))
}

impl Pane {
    fn zoom(&self) -> f64 {
        unsafe { self.ivars().web.pageZoom() }
    }

    fn spot(&self, event: &NSEvent) -> (f64, f64) {
        let (p, z) = (self.convertPoint_fromView(event.locationInWindow(), None), self.zoom());
        (p.x / z, p.y / z)
    }

    fn tell(&self, what: Touch) {
        if self.ivars().takes.get() {
            (self.ivars().heard)(what);
        }
    }

    fn paint(&self, part: &Part, zoom: f64) {
        let p = &part.at;
        let all = CGRect::new(CGPoint::new(p.x * zoom, p.y * zoom), CGSize::new(p.width * zoom, p.height * zoom));
        if let Some(label) = &part.label {
            let padded = shrink(all, part.border, zoom);
            let content = shrink(padded, part.padding, zoom);
            blue(0.12).setFill();
            let ring = NSBezierPath::bezierPathWithRect(padded);
            ring.appendBezierPathWithRect(content);
            ring.setWindingRule(NSWindingRule::EvenOdd);
            ring.fill();
            blue(0.16).setFill();
            NSBezierPath::bezierPathWithRect(content).fill();
            self.name(label, all);
        }
        let line = NSBezierPath::bezierPathWithRect(CGRect::new(
            CGPoint::new(all.origin.x + 0.5, all.origin.y + 0.5),
            CGSize::new((all.size.width - 1.).max(0.), (all.size.height - 1.).max(0.)),
        ));
        line.setLineWidth(1.);
        blue(1.).setStroke();
        line.stroke();
    }

    /// Its name and size, below it or above it, wherever there is room.
    fn name(&self, label: &str, by: CGRect) {
        let (font, white) = (NSFont::systemFontOfSize(11.), NSColor::whiteColor());
        let names = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
        let looks: Retained<NSDictionary<NSString, AnyObject>> =
            NSDictionary::from_slices(&names, &[AsRef::<AnyObject>::as_ref(&*font), AsRef::<AnyObject>::as_ref(&*white)]);
        let (text, area) = (NSString::from_str(label), self.bounds().size);
        let size = unsafe { text.sizeWithAttributes(Some(&looks)) };
        let (w, h) = (size.width + 12., size.height + 6.);
        let below = by.origin.y + by.size.height + 6.;
        let y = if below + h <= area.height { below } else { by.origin.y - 6. - h };
        let (x, y) = (by.origin.x.min(area.width - w - 4.).max(4.), y.min(area.height - h - 4.).max(4.));
        NSColor::colorWithSRGBRed_green_blue_alpha(0.13, 0.13, 0.15, 0.95).setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(CGRect::new(CGPoint::new(x, y), CGSize::new(w, h)), 4., 4.).fill();
        unsafe { text.drawAtPoint_withAttributes(CGPoint::new(x + 6., y + 3.), Some(&looks)) };
    }
}

/// The page has another place in its view, so its pane goes there too.
pub(super) fn follow(outer: &NSView, page: CGRect) {
    for view in outer.subviews().iter().filter(|v| v.downcast_ref::<Pane>().is_some()) {
        view.setFrame(page);
    }
}

/// The pane over one page. It goes away when this is dropped.
pub struct Glass(Retained<Pane>);

impl Glass {
    pub fn over(main: Main, view: &View, heard: Rc<dyn Fn(Touch)>) -> Self {
        let (outer, web) = (view.outer(), view.web());
        let web_frame = web.frame();
        let this = Pane::alloc(main).set_ivars(Inner { web, heard, takes: Cell::new(false), part: RefCell::default() });
        let pane: Retained<Pane> = unsafe { msg_send![super(this), initWithFrame: web_frame] };
        pane.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        let how = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect;
        let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), pane.bounds(), how, Some(&pane), None) };
        pane.addTrackingArea(&area);
        outer.addSubview(&pane);
        Self(pane)
    }

    /// Whether the mouse and the keyboard are for the pane, or for what is under it.
    pub fn take(&self, yes: bool) {
        self.0.ivars().takes.set(yes);
        if let Some(window) = self.0.window() {
            window.invalidateCursorRectsForView(&self.0);
            if yes {
                window.makeFirstResponder(Some(&self.0));
            }
        }
    }

    pub fn show(&self, part: Option<Part>) {
        self.0.ivars().part.replace(part);
        self.0.setNeedsDisplay(true);
    }

    /// Whether the page is still there.
    pub fn is_there(&self) -> bool {
        self.0.window().is_some()
    }

    /// For tests: only what is drawn on the pane, as a PNG.
    pub fn picture(&self) -> Option<Vec<u8>> {
        let rep = self.0.bitmapImageRepForCachingDisplayInRect(self.0.bounds())?;
        self.0.cacheDisplayInRect_toBitmapImageRep(self.0.bounds(), &rep);
        Some(unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?.to_vec())
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.0.ivars().takes.set(false);
        self.0.removeFromSuperview();
    }
}
