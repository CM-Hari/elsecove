//! A clear pane over a page. It shows which part of the page is meant, and takes the mouse while you point at something, so that the page never hears of it.
use super::{Main, View, shot, stage};
use crate::common::{Part, Place, Touch};
use gtk::{cairo, gdk, glib, pango, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use webkit6::prelude::*;

struct Inner {
    web: webkit6::WebView,
    heard: Rc<dyn Fn(Touch)>,
    /// The mouse is ours.
    takes: Cell<bool>,
    part: RefCell<Option<Part>>,
    at: Cell<(f64, f64)>,
}

thread_local! { static ALL: RefCell<Vec<(glib::WeakRef<gtk::DrawingArea>, Rc<Inner>)>> = const { RefCell::new(Vec::new()) }; }

/// The pane over one page. It goes away when this is dropped.
pub struct Glass(gtk::DrawingArea, Rc<Inner>);

impl Inner {
    fn tell(&self, what: impl Fn(f64, f64) -> Touch, x: f64, y: f64) {
        if self.takes.get() {
            self.at.set((x, y));
            let zoom = self.web.zoom_level();
            (self.heard)(what(x / zoom, y / zoom));
        }
    }
}

impl Glass {
    pub fn over(_: Main, view: &View, heard: Rc<dyn Fn(Touch)>) -> Self {
        let pane = gtk::DrawingArea::new();
        pane.set_can_target(false);
        let inner = Rc::new(Inner { web: view.web.clone(), heard, takes: Cell::new(false), part: RefCell::default(), at: Cell::default() });

        let i = inner.clone();
        pane.set_draw_func(move |_, pen, w, h| {
            if let Some(part) = &*i.part.borrow() {
                let _ = paint(pen, part, i.web.zoom_level(), f64::from(w), f64::from(h));
            }
        });
        let mouse = gtk::EventControllerMotion::new();
        let i = inner.clone();
        mouse.connect_motion(move |_, x, y| i.tell(Touch::Move, x, y));
        let i = inner.clone();
        mouse.connect_leave(move |_| {
            if i.takes.get() {
                (i.heard)(Touch::Leave);
            }
        });
        pane.add_controller(mouse);
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        let i = inner.clone();
        click.connect_pressed(move |_, _, x, y| i.tell(Touch::Press, x, y));
        pane.add_controller(click);
        // The page scrolls as ever, and something else comes under the mouse.
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let i = inner.clone();
        wheel.connect_scroll(move |c, dx, dy| {
            let step = if c.unit() == gdk::ScrollUnit::Wheel { 60. } else { 1. };
            let text = format!("scrollBy({}, {})", dx * step, dy * step);
            i.web.evaluate_javascript(&text, Some("own"), None, None::<&gtk::gio::Cancellable>, |_| {});
            let (x, y) = i.at.get();
            i.tell(Touch::Move, x, y);
            glib::Propagation::Stop
        });
        pane.add_controller(wheel);
        let keys = gtk::EventControllerKey::new();
        let i = inner.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape && i.takes.get() {
                (i.heard)(Touch::Escape);
            }
            glib::Propagation::Stop
        });
        pane.add_controller(keys);

        view.outer.add(&pane);
        view.outer.place(&pane, view.outer.place_of(&view.web));
        ALL.with_borrow_mut(|all| {
            all.retain(|(p, _)| p.upgrade().is_some());
            all.push((pane.downgrade(), inner.clone()));
        });
        Self(pane, inner)
    }

    /// For tests: the mouse on this widget, if it is a pane.
    pub(super) fn touch(widget: &gtk::Widget, x: f64, y: f64, click: bool) -> bool {
        let found =
            ALL.with_borrow(|all| all.iter().find(|(p, _)| p.upgrade().is_some_and(|p| p.upcast_ref::<gtk::Widget>() == widget)).map(|(_, i)| i.clone()));
        let Some(inner) = found else { return false };
        inner.tell(Touch::Move, x, y);
        if click {
            inner.tell(Touch::Press, x, y);
        }
        true
    }

    /// Whether the mouse and the keyboard are for the pane, or for what is under it.
    pub fn take(&self, yes: bool) {
        self.1.takes.set(yes);
        self.0.set_can_target(yes);
        self.0.set_focusable(yes);
        self.0.set_cursor_from_name(yes.then_some("crosshair"));
        if yes {
            self.0.grab_focus();
        }
    }

    pub fn show(&self, part: Option<Part>) {
        self.1.part.replace(part);
        self.0.queue_draw();
    }

    /// Whether the page is still there.
    pub fn is_there(&self) -> bool {
        self.0.root().is_some()
    }

    /// For tests: only what is drawn on the pane, as a PNG.
    pub fn picture(&self) -> Option<Vec<u8>> {
        shot::of_widget(self.0.upcast_ref())
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.1.takes.set(false);
        stage::leave(self.0.upcast_ref());
    }
}

fn blue(pen: &cairo::Context, a: f64) {
    pen.set_source_rgba(76. / 255., 122. / 255., 1., a);
}

fn shrink(r: Place, by: [f64; 4], zoom: f64) -> Place {
    let [t, rt, b, l] = by.map(|n| n.max(0.) * zoom);
    Place { x: r.x + l, y: r.y + t, width: (r.width - l - rt).max(0.), height: (r.height - t - b).max(0.) }
}

fn paint(pen: &cairo::Context, part: &Part, zoom: f64, w: f64, h: f64) -> Result<(), cairo::Error> {
    let p = part.at;
    let all = Place { x: p.x * zoom, y: p.y * zoom, width: p.width * zoom, height: p.height * zoom };
    let draw = |r: Place| pen.rectangle(r.x, r.y, r.width, r.height);
    if let Some(label) = &part.label {
        let padded = shrink(all, part.border, zoom);
        let content = shrink(padded, part.padding, zoom);
        blue(pen, 0.12);
        pen.set_fill_rule(cairo::FillRule::EvenOdd);
        draw(padded);
        draw(content);
        pen.fill()?;
        blue(pen, 0.16);
        draw(content);
        pen.fill()?;
        name(pen, label, all, w, h)?;
    }
    pen.set_line_width(1.);
    blue(pen, 1.);
    draw(Place { x: all.x + 0.5, y: all.y + 0.5, width: (all.width - 1.).max(0.), height: (all.height - 1.).max(0.) });
    pen.stroke()
}

/// Its name and size, below it or above it, wherever there is room.
fn name(pen: &cairo::Context, label: &str, by: Place, wide: f64, tall: f64) -> Result<(), cairo::Error> {
    let text = pangocairo_layout(pen, label);
    let (tw, th) = text.pixel_size();
    let (w, h) = (f64::from(tw) + 12., f64::from(th) + 6.);
    let below = by.y + by.height + 6.;
    let y = if below + h <= tall { below } else { by.y - 6. - h };
    let (x, y) = (by.x.min(wide - w - 4.).max(4.), y.min(tall - h - 4.).max(4.));
    pen.set_source_rgba(0.13, 0.13, 0.15, 0.95);
    pen.new_path();
    let quarter = std::f64::consts::FRAC_PI_2;
    for (i, (cx, cy)) in [(x + w - 4., y + 4.), (x + w - 4., y + h - 4.), (x + 4., y + h - 4.), (x + 4., y + 4.)].into_iter().enumerate() {
        pen.arc(cx, cy, 4., quarter * (i as f64 - 1.), quarter * i as f64);
    }
    pen.close_path();
    pen.fill()?;
    pen.set_source_rgb(1., 1., 1.);
    pen.move_to(x + 6., y + 3.);
    pangocairo::functions::show_layout(pen, &text);
    Ok(())
}

fn pangocairo_layout(pen: &cairo::Context, label: &str) -> pango::Layout {
    let text = pangocairo::functions::create_layout(pen);
    text.set_font_description(Some(&pango::FontDescription::from_string("Sans 11px")));
    text.set_text(label);
    text
}
