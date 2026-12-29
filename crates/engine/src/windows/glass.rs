//! A clear pane over a page. It shows which part of the page is meant, and takes the mouse while you point at something, so that the page never hears of it.
use super::{
    Main, View,
    paint::{colour, rect},
    scene::{Node, What, with_kit},
    web::{OWN, Web},
    window::Frame,
};
use crate::common::{Part, Place, Touch};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};
use windows::{
    Win32::{
        Graphics::{
            Direct2D::{
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DeviceContext,
            },
            DirectWrite::{DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_METRICS},
        },
        UI::WindowsAndMessaging::{WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL},
    },
    core::{Result, w},
};
use windows_numerics::Vector2;

const BLUE: u32 = 0x4c_7a_ff;

pub(super) struct Inner {
    main: Main,
    web: Rc<Web>,
    pub node: Node,
    heard: Rc<dyn Fn(Touch)>,
    /// The mouse is ours.
    takes: Cell<bool>,
    part: RefCell<Option<Part>>,
    at: Cell<(f64, f64)>,
}

thread_local! { static ALL: RefCell<Vec<Weak<Inner>>> = const { RefCell::new(Vec::new()) }; }

/// The pane over one page. It goes away when this is dropped.
pub struct Glass(Rc<Inner>);

/// Escape ends the pointing in this window. True if there was any.
pub(super) fn escape(frame: &Rc<Frame>) -> bool {
    let all: Vec<_> = ALL.with_borrow(|a| a.iter().filter_map(Weak::upgrade).collect());
    let hit = all.iter().find(|p| p.takes.get() && p.node.frame().is_some_and(|f| Rc::ptr_eq(&f, frame)));
    hit.map(|p| p.say(Touch::Escape)).is_some()
}

impl Inner {
    fn say(&self, what: Touch) {
        let heard = self.heard.clone();
        super::soon(self.main, move |_| heard(what));
    }

    fn tell(&self, what: impl Fn(f64, f64) -> Touch, x: f64, y: f64) {
        if self.takes.get() {
            self.at.set((x, y));
            let zoom = self.web.zoomed();
            self.say(what(x / zoom, y / zoom));
        }
    }

    pub fn takes(&self) -> bool {
        self.takes.get()
    }

    pub fn left(&self) {
        if self.takes.get() {
            self.say(Touch::Leave);
        }
    }

    pub fn mouse(&self, what: u32, wheel: i32, x: f64, y: f64) {
        match what {
            WM_MOUSEMOVE => self.tell(Touch::Move, x, y),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.tell(Touch::Press, x, y),
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                // The page scrolls as ever, and something else comes under the mouse. One step of a wheel is 120.
                let by = f64::from(wheel) / 120. * 60.;
                let (dx, dy) = if what == WM_MOUSEWHEEL { (0., -by) } else { (by, 0.) };
                self.web.eval(Some(OWN), format!("(scrollBy({dx}, {dy}), '')"), false, |_| {});
                let (x, y) = self.at.get();
                self.tell(Touch::Move, x, y);
            }
            _ => {}
        }
    }

    pub fn draw(&self) {
        let (p, k) = self.node.0.now.get();
        let part = self.part.borrow();
        let Some(part) = part.as_ref().filter(|_| p.width >= 1. && p.height >= 1.) else { return self.node.draw(None) };
        let zoom = self.web.zoomed();
        let made = with_kit(|kit| {
            kit.surface(p.width as u32, p.height as u32, |pen, (left, top)| unsafe {
                // Drawn in points, from the corner that the system chose.
                pen.SetTransform(&windows_numerics::Matrix3x2 { M11: k as f32, M12: 0., M21: 0., M22: k as f32, M31: left, M32: top });
                pen.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                pen.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                paint(kit, pen, part, zoom, p.width / k, p.height / k)
            })
        });
        self.node.draw(made.as_ref());
    }
}

impl Glass {
    pub fn over(main: Main, view: &View, heard: Rc<dyn Fn(Touch)>) -> Self {
        let inner = Rc::new_cyclic(|me: &Weak<Inner>| Inner {
            main,
            web: view.web.clone(),
            node: Node::new(What::Pane(me.clone())).expect("something to draw on"),
            heard,
            takes: Cell::new(false),
            part: RefCell::default(),
            at: Cell::default(),
        });
        view.outer.add(&inner.node);
        inner.node.place(view.web.node.place_of());
        ALL.with_borrow_mut(|all| {
            all.retain(|p| p.strong_count() > 0);
            all.push(Rc::downgrade(&inner));
        });
        Self(inner)
    }

    /// Whether the mouse and the keyboard are for the pane, or for what is under it.
    pub fn take(&self, yes: bool) {
        if self.0.takes.replace(yes) != yes
            && let Some(frame) = self.0.node.frame()
        {
            if yes { frame.alone() } else { frame.back_to(&self.0.web) }
        }
    }

    pub fn show(&self, part: Option<Part>) {
        self.0.part.replace(part);
        self.0.draw();
    }

    /// Whether the page is still there.
    pub fn is_there(&self) -> bool {
        self.0.node.frame().is_some()
    }

    /// For tests: only what is drawn on the pane, as a PNG.
    pub fn picture(&self) -> Option<Vec<u8>> {
        let (p, k) = self.0.node.0.now.get();
        let part = self.0.part.borrow();
        let picture = super::paint::Bitmap::drawn(p.width as u32, p.height as u32, |kit, pen| match &*part {
            Some(part) => unsafe {
                pen.SetTransform(&windows_numerics::Matrix3x2 { M11: k as f32, M12: 0., M21: 0., M22: k as f32, M31: 0., M32: 0. });
                paint(kit, pen, part, self.0.web.zoomed(), p.width / k, p.height / k)
            },
            None => Ok(()),
        });
        picture?.file(None)
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.take(false);
        self.0.node.leave();
    }
}

fn shrink(r: Place, by: [f64; 4], zoom: f64) -> Place {
    let [t, rt, b, l] = by.map(|n| n.max(0.) * zoom);
    Place { x: r.x + l, y: r.y + t, width: (r.width - l - rt).max(0.), height: (r.height - t - b).max(0.) }
}

fn paint(kit: &super::scene::Kit, pen: &ID2D1DeviceContext, part: &Part, zoom: f64, w: f64, h: f64) -> Result<()> {
    let p = part.at;
    let all = Place { x: p.x * zoom, y: p.y * zoom, width: p.width * zoom, height: p.height * zoom };
    unsafe {
        if let Some(label) = &part.label {
            let padded = shrink(all, part.border, zoom);
            let content = shrink(padded, part.padding, zoom);
            let around = colour(pen, BLUE, 0.12)?;
            // What is between the two, as four strips.
            let (low, right) = (content.y + content.height, content.x + content.width);
            for strip in [
                Place { height: content.y - padded.y, ..padded },
                Place { y: low, height: padded.y + padded.height - low, ..padded },
                Place { x: padded.x, y: content.y, width: content.x - padded.x, height: content.height },
                Place { x: right, y: content.y, width: padded.x + padded.width - right, height: content.height },
            ] {
                if strip.width > 0. && strip.height > 0. {
                    pen.FillRectangle(&rect(strip), &around);
                }
            }
            pen.FillRectangle(&rect(content), &colour(pen, BLUE, 0.16)?);
            name(kit, pen, label, all, w, h)?;
        }
        let line = Place { x: all.x + 0.5, y: all.y + 0.5, width: (all.width - 1.).max(0.), height: (all.height - 1.).max(0.) };
        pen.DrawRectangle(&rect(line), &colour(pen, BLUE, 1.)?, 1., None);
    }
    Ok(())
}

/// Its name and size, below it or above it, wherever there is room.
fn name(kit: &super::scene::Kit, pen: &ID2D1DeviceContext, label: &str, by: Place, wide: f64, tall: f64) -> Result<()> {
    unsafe {
        let usual = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL);
        let font = kit.write.CreateTextFormat(w!("Segoe UI"), None, usual.0, usual.1, usual.2, 11., w!("en-us"))?;
        let words: Vec<u16> = label.encode_utf16().collect();
        let text = kit.write.CreateTextLayout(&words, &font, 10_000., 100.)?;
        let mut size = DWRITE_TEXT_METRICS::default();
        text.GetMetrics(&mut size)?;
        let (w, h) = (f64::from(size.width).ceil() + 12., f64::from(size.height).ceil() + 6.);
        let below = by.y + by.height + 6.;
        let y = if below + h <= tall { below } else { by.y - 6. - h };
        let (x, y) = (by.x.min(wide - w - 4.).max(4.), y.min(tall - h - 4.).max(4.));
        let shape = D2D1_ROUNDED_RECT { rect: rect(Place { x, y, width: w, height: h }), radiusX: 4., radiusY: 4. };
        pen.FillRoundedRectangle(&shape, &colour(pen, 0x21_21_26, 0.95)?);
        pen.DrawTextLayout(Vector2 { X: x as f32 + 6., Y: y as f32 + 3. }, &text, &colour(pen, 0xff_ff_ff, 1.)?, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }
    Ok(())
}
