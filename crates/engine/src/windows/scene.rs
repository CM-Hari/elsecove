//! What lies in a window: layers over each other, each exactly where it was put. The system's compositor puts them together, so that a page can have round corners and be
//! seen through, and nothing flickers while it moves.
use super::{Main, glass, paint, run::soon, tools, web::Web, window::Frame};
use crate::common::Place;
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::{Rc, Weak},
};
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct2D::{D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1},
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device},
            DirectComposition::{DCompositionCreateDevice3, IDCompositionDesktopDevice, IDCompositionSurface, IDCompositionTarget, IDCompositionVisual2},
            DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory},
            Dxgi::{
                Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM},
                IDXGIDevice,
            },
        },
    },
    core::{Interface, Result},
};

/// What draws and puts together.
pub(super) struct Kit {
    pub device: ID2D1Device,
    pub comp: IDCompositionDesktopDevice,
    pub write: IDWriteFactory,
}

thread_local! {
    static KIT: OnceCell<Option<Kit>> = const { OnceCell::new() };
    static CHANGED: Cell<bool> = const { Cell::new(false) };
}

impl Kit {
    fn new() -> Result<Self> {
        unsafe {
            let mut made: Option<ID3D11Device> = None;
            let mut make =
                |how| D3D11CreateDevice(None, how, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut made), None, None);
            // Without a graphics card the processor does it.
            make(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| make(D3D_DRIVER_TYPE_WARP))?;
            let base: IDXGIDevice = made.ok_or_else(windows::core::Error::empty)?.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device = factory.CreateDevice(&base)?;
            let comp = DCompositionCreateDevice3(&device)?;
            Ok(Self { device, comp, write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? })
        }
    }

    /// A small picture that is drawn once. The size is in pixels.
    pub fn surface(&self, wide: u32, tall: u32, draw: impl FnOnce(&ID2D1DeviceContext, (f32, f32)) -> Result<()>) -> Result<IDCompositionSurface> {
        unsafe {
            let surface = self.comp.CreateSurface(wide.max(1), tall.max(1), DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
            let mut at = Default::default();
            let pen: ID2D1DeviceContext = surface.BeginDraw(None, &mut at)?;
            pen.SetDpi(96., 96.);
            pen.Clear(None);
            let drawn = draw(&pen, (at.x as f32, at.y as f32));
            surface.EndDraw()?;
            drawn.map(|()| surface)
        }
    }
}

pub(super) fn with_kit<T>(f: impl FnOnce(&Kit) -> Result<T>) -> Option<T> {
    KIT.with(|kit| match kit.get_or_init(|| Kit::new().inspect_err(|e| eprintln!("nothing can be drawn: {e}")).ok()) {
        Some(kit) => f(kit).inspect_err(|e| eprintln!("could not be drawn: {e}")).ok(),
        None => None,
    })
}

/// Shows all that was changed, at once.
pub(super) fn show_now() {
    CHANGED.set(false);
    with_kit(|k| unsafe { k.comp.Commit() });
}

/// Shows it soon, together with everything else that changes now.
fn changed() {
    if let Some(main) = Main::new().filter(|_| !CHANGED.replace(true)) {
        soon(main, |_| {
            if CHANGED.get() {
                show_now();
            }
        });
    }
}

pub(super) enum What {
    /// Only holds others.
    Group,
    Page(Weak<Web>),
    Pane(Weak<glass::Inner>),
    /// The window's three round buttons.
    Lights,
    Picture(paint::Bitmap),
    /// The developer tools, a window of the engine in ours. The system draws it over all else.
    Guest(Weak<tools::Guest>),
}

pub(super) struct Inner {
    pub visual: IDCompositionVisual2,
    what: What,
    /// In its parent, in points. Without one it fills all of it.
    at: Cell<Option<Place>>,
    /// Where it is in the window now, in pixels, and how many of them make a point.
    pub now: Cell<(Place, f64)>,
    hidden: Cell<bool>,
    radius: Cell<f64>,
    opacity: Cell<f64>,
    kids: RefCell<Vec<Node>>,
    over: RefCell<Weak<Inner>>,
    /// Only the lowest one of a window has it.
    home: RefCell<Weak<Frame>>,
    /// While this one fills the whole window, nothing else is seen.
    only: RefCell<Weak<Inner>>,
    shown: Cell<Option<(Place, f64)>>,
}

#[derive(Clone)]
pub(super) struct Node(pub Rc<Inner>);

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

fn whole(p: Place) -> Place {
    let (x, y) = (p.x.round(), p.y.round());
    Place { x, y, width: ((p.x + p.width).round() - x).max(0.), height: ((p.y + p.height).round() - y).max(0.) }
}

impl Node {
    pub fn new(what: What) -> Option<Self> {
        let visual = with_kit(|k| unsafe { k.comp.CreateVisual() })?;
        Some(Self(Rc::new(Inner {
            visual,
            what,
            at: Cell::new(None),
            now: Cell::new((Place::default(), 1.)),
            hidden: Cell::new(false),
            radius: Cell::new(0.),
            opacity: Cell::new(1.),
            kids: RefCell::default(),
            over: RefCell::default(),
            home: RefCell::default(),
            only: RefCell::default(),
            shown: Cell::new(None),
        })))
    }

    pub fn id(&self) -> usize {
        Rc::as_ptr(&self.0) as usize
    }

    pub fn belongs(&self, to: &Rc<Frame>) {
        self.0.home.replace(Rc::downgrade(to));
    }

    /// Makes this the lowest one of a window.
    pub fn lowest(&self, win: HWND) -> Option<IDCompositionTarget> {
        with_kit(|k| unsafe {
            let target = k.comp.CreateTargetForHwnd(win, false)?;
            target.SetRoot(&self.0.visual)?;
            Ok(target)
        })
    }

    pub fn parent(&self) -> Option<Node> {
        self.0.over.borrow().upgrade().map(Node)
    }

    pub fn frame(&self) -> Option<Rc<Frame>> {
        let mut at = self.clone();
        while let Some(up) = at.parent() {
            at = up;
        }
        at.0.home.borrow().upgrade()
    }

    pub fn kids(&self) -> Vec<Node> {
        self.0.kids.borrow().clone()
    }

    /// Puts it on top of the others, or brings it back to the top.
    pub fn add(&self, kid: &Node) {
        let mine = kid.parent().as_ref() == Some(self);
        if mine {
            if self.0.kids.borrow().last() == Some(kid) {
                return;
            }
            self.0.kids.borrow_mut().retain(|k| k != kid);
        } else {
            kid.leave();
            kid.0.over.replace(Rc::downgrade(&self.0));
        }
        self.0.kids.borrow_mut().push(kid.clone());
        self.stack();
        if !mine {
            kid.settled();
            self.arrange(kid);
        }
    }

    pub fn remove(&self, kid: &Node) {
        let had = self.0.kids.borrow().len();
        self.0.kids.borrow_mut().retain(|k| k != kid);
        if self.0.kids.borrow().len() != had {
            kid.0.over.replace(Weak::new());
            self.stack();
        }
    }

    /// Takes it out of whatever holds it.
    pub fn leave(&self) {
        if let Some(up) = self.parent() {
            up.remove(self);
        }
    }

    /// Hands the order of the visible ones to the compositor. They change together, so nothing flickers.
    fn stack(&self) {
        unsafe {
            let _ = self.0.visual.RemoveAllVisuals();
            let only = self.filled_by();
            for kid in self.0.kids.borrow().iter().filter(|k| !k.0.hidden.get() && only.as_ref().is_none_or(|o| o == *k)) {
                // Below no other one, which means on top.
                let _ = self.0.visual.AddVisual(&kid.0.visual, false, None);
            }
        }
        changed();
    }

    /// A page belongs to the window it is shown in.
    fn settled(&self) {
        if let Some(web) = self.web() {
            web.settle(self.frame());
        }
        if let What::Guest(guest) = &self.0.what
            && let Some(guest) = guest.upgrade()
        {
            guest.rest(self.frame().as_ref(), self.seen());
        }
        self.kids().iter().for_each(Node::settled);
    }

    pub fn web(&self) -> Option<Rc<Web>> {
        if let What::Page(web) = &self.0.what { web.upgrade() } else { None }
    }

    pub fn place(&self, at: Option<Place>) {
        if self.0.at.replace(at) != at || self.0.shown.get().is_none() {
            self.refit();
        }
    }

    pub fn place_of(&self) -> Option<Place> {
        self.0.at.get()
    }

    /// Its size in points.
    pub fn size(&self) -> (f64, f64) {
        let (p, k) = self.0.now.get();
        (p.width / k, p.height / k)
    }

    pub fn hide(&self, yes: bool) {
        if self.0.hidden.replace(yes) != yes {
            if let Some(up) = self.parent() {
                up.stack();
            }
            self.seen_again();
        }
    }

    /// Whether it and all that holds it are to be seen.
    pub fn seen(&self) -> bool {
        !self.0.hidden.get() && self.parent().map_or_else(|| self.0.home.borrow().strong_count() > 0, |up| up.seen())
    }

    fn seen_again(&self) {
        if let Some(web) = self.web() {
            web.rest();
        }
        if let What::Guest(guest) = &self.0.what
            && let Some(guest) = guest.upgrade()
        {
            guest.rest(self.frame().as_ref(), self.seen());
        }
        self.kids().iter().for_each(Node::seen_again);
    }

    pub fn round(&self, radius: f64) {
        if (self.0.radius.replace(radius) - radius).abs() > 1e-6 {
            self.cut();
            changed();
        }
    }

    pub fn fade(&self, opacity: f64) {
        if (self.0.opacity.replace(opacity) - opacity).abs() > 1e-6 {
            with_kit(|k| unsafe {
                let how = k.comp.CreateEffectGroup()?;
                how.SetOpacity2(opacity as f32)?;
                self.0.visual.SetEffect(&how)
            });
            changed();
        }
    }

    /// Shows a drawing. It counts from the top left corner.
    pub fn draw(&self, what: Option<&IDCompositionSurface>) {
        unsafe {
            let _ = match what {
                Some(s) => self.0.visual.SetContent(s),
                None => self.0.visual.SetContent(None),
            };
        }
        changed();
    }

    /// Lets this one fill everything, or gives all of them their places back.
    pub fn only(&self, kid: Option<&Node>) {
        let was = self.0.only.replace(kid.map(|k| Rc::downgrade(&k.0)).unwrap_or_default());
        self.stack();
        for one in kid.cloned().into_iter().chain(was.upgrade().map(Node)) {
            self.arrange(&one);
        }
    }

    pub fn filled_by(&self) -> Option<Node> {
        self.0.only.borrow().upgrade().map(Node)
    }

    fn refit(&self) {
        match (self.parent(), self.frame()) {
            (Some(up), _) => up.arrange(self),
            (None, Some(frame)) => frame.fit(),
            _ => {}
        }
    }

    fn arrange(&self, kid: &Node) {
        let (p, k) = self.0.now.get();
        let whole_one = self.filled_by().as_ref() == Some(kid);
        let at = kid.0.at.get().filter(|_| !whole_one).unwrap_or(Place { x: 0., y: 0., width: p.width / k, height: p.height / k });
        kid.fit(whole(Place { x: p.x + at.x * k, y: p.y + at.y * k, width: at.width * k, height: at.height * k }), (p.x, p.y), k);
    }

    /// Gives it this place in the window, in pixels.
    pub fn fit(&self, to: Place, from: (f64, f64), k: f64) {
        self.0.now.set((to, k));
        if self.0.shown.replace(Some((to, k))) != Some((to, k)) || self.web().is_some() {
            unsafe {
                let _ = self.0.visual.SetOffsetX2((to.x - from.0) as f32);
                let _ = self.0.visual.SetOffsetY2((to.y - from.1) as f32);
            }
            self.cut();
            match &self.0.what {
                What::Page(web) => {
                    if let Some(web) = web.upgrade() {
                        web.fit(to, k);
                    }
                }
                What::Pane(pane) => {
                    if let Some(pane) = pane.upgrade() {
                        pane.draw();
                    }
                }
                What::Lights => {
                    if let Some(frame) = self.frame() {
                        frame.draw_lights();
                    }
                }
                What::Picture(picture) => {
                    let made = with_kit(|kit| picture.surface(kit, to.width, to.height));
                    self.draw(made.as_ref());
                }
                What::Guest(guest) => {
                    if let Some(guest) = guest.upgrade() {
                        guest.fit(to);
                    }
                }
                What::Group => {}
            }
            changed();
        }
        for kid in self.kids() {
            self.arrange(&kid);
        }
    }

    /// Nothing reaches beyond its place, and its corners are as round as they should be.
    fn cut(&self) {
        let (p, k) = self.0.now.get();
        let r = (self.0.radius.get() * k) as f32;
        with_kit(|kit| unsafe {
            let clip = kit.comp.CreateRectangleClip()?;
            clip.SetRight2(p.width as f32)?;
            clip.SetBottom2(p.height as f32)?;
            for corner in [
                clip.SetTopLeftRadiusX2(r),
                clip.SetTopLeftRadiusY2(r),
                clip.SetTopRightRadiusX2(r),
                clip.SetTopRightRadiusY2(r),
                clip.SetBottomLeftRadiusX2(r),
                clip.SetBottomLeftRadiusY2(r),
                clip.SetBottomRightRadiusX2(r),
                clip.SetBottomRightRadiusY2(r),
            ] {
                corner?;
            }
            self.0.visual.SetClip(&clip)
        });
    }

    /// What takes the mouse there, and where that is in it. All in points.
    pub fn hit(&self, x: f64, y: f64) -> Option<(Node, f64, f64)> {
        let (me, k) = self.0.now.get();
        let kids = self.kids();
        let only = self.filled_by();
        for kid in kids.iter().rev().filter(|n| !n.0.hidden.get() && only.as_ref().is_none_or(|o| o == *n)) {
            let p = kid.0.now.get().0;
            let (px, py) = (x - (p.x - me.x) / k, y - (p.y - me.y) / k);
            if px < 0. || py < 0. || px >= p.width / k || py >= p.height / k {
                continue;
            }
            let hit = match &kid.0.what {
                What::Group => kid.hit(px, py),
                What::Page(web) => web.upgrade().filter(|w| w.takes(px, py)).map(|_| (kid.clone(), px, py)),
                What::Pane(pane) => pane.upgrade().filter(|p| p.takes()).map(|_| (kid.clone(), px, py)),
                What::Lights => Some((kid.clone(), px, py)),
                What::Picture(_) | What::Guest(_) => None,
            };
            if hit.is_some() {
                return hit;
            }
        }
        None
    }

    pub fn pane(&self) -> Option<Rc<glass::Inner>> {
        if let What::Pane(p) = &self.0.what { p.upgrade() } else { None }
    }

    pub fn is_lights(&self) -> bool {
        matches!(self.0.what, What::Lights)
    }

    pub fn is_picture(&self) -> bool {
        matches!(self.0.what, What::Picture(_))
    }
}
