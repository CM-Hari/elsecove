//! A place where views lie over each other, each exactly where it was put. GTK's own containers would let a page decide how small the window may become.
use crate::Place;
use gtk::{glib, graphene, gsk, prelude::*, subclass::prelude::*};
use std::cell::{Cell, RefCell};

type Paint = Box<dyn Fn(&gtk::Snapshot, f64, f64)>;

mod inside {
    use super::*;

    #[derive(Default)]
    pub struct Stage {
        /// Without a place a view fills all of it.
        pub places: RefCell<Vec<(gtk::Widget, Option<Place>)>>,
        pub sized: RefCell<Option<Box<dyn Fn()>>>,
        pub size: Cell<(i32, i32)>,
        pub paint: RefCell<Option<Paint>>,
        /// While this one fills the whole window, nothing else is seen.
        pub only: RefCell<Option<gtk::Widget>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stage {
        const NAME: &'static str = "EngineStage";
        type Type = super::Stage;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Stage {
        fn dispose(&self) {
            self.places.take();
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Stage {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let only = self.only.borrow().clone();
            for (child, at) in &*self.places.borrow() {
                let whole = only.as_ref() == Some(child);
                child.set_child_visible(only.is_none() || whole);
                let p = at.filter(|_| !whole).unwrap_or(Place { x: 0., y: 0., width: width.into(), height: height.into() });
                // GTK wants to be asked before it gives a size.
                let _ = child.measure(gtk::Orientation::Horizontal, -1);
                let to = gsk::Transform::new().translate(&graphene::Point::new(p.x as f32, p.y as f32));
                child.allocate(p.width.round().max(0.) as i32, p.height.round().max(0.) as i32, -1, Some(to));
            }
            let mut child = self.obj().first_child();
            while let Some(c) = child {
                if let Some(menu) = c.downcast_ref::<gtk::Popover>() {
                    menu.present();
                }
                child = c.next_sibling();
            }
            if self.size.replace((width, height)) != (width, height)
                && let Some(f) = &*self.sized.borrow()
            {
                f();
            }
        }

        fn snapshot(&self, to: &gtk::Snapshot) {
            self.parent_snapshot(to);
            if let Some(f) = &*self.paint.borrow() {
                f(to, self.obj().width().into(), self.obj().height().into());
            }
        }
    }
}

glib::wrapper! {
    pub struct Stage(ObjectSubclass<inside::Stage>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Stage {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Puts a view on top of the others, or brings it back to the top.
    pub fn add(&self, child: &impl IsA<gtk::Widget>) {
        let child = child.upcast_ref::<gtk::Widget>();
        let mine = child.parent().is_some_and(|p| p == *self.upcast_ref::<gtk::Widget>());
        if !mine {
            if child.parent().is_some() {
                child.unparent();
            }
            self.imp().places.borrow_mut().push((child.clone(), None));
        }
        child.insert_before(self, None::<&gtk::Widget>);
    }

    pub fn place(&self, child: &impl IsA<gtk::Widget>, at: Option<Place>) {
        let child = child.upcast_ref::<gtk::Widget>();
        let mut changed = false;
        for (w, place) in &mut *self.imp().places.borrow_mut() {
            if w == child && *place != at {
                (*place, changed) = (at, true);
            }
        }
        if changed {
            self.queue_allocate();
        }
    }

    pub fn place_of(&self, child: &impl IsA<gtk::Widget>) -> Option<Place> {
        let child = child.upcast_ref::<gtk::Widget>();
        self.imp().places.borrow().iter().find(|(w, _)| w == child).and_then(|(_, at)| *at)
    }

    pub fn remove(&self, child: &impl IsA<gtk::Widget>) {
        let child = child.upcast_ref::<gtk::Widget>();
        self.imp().places.borrow_mut().retain(|(w, _)| w != child);
        let mut only = self.imp().only.borrow_mut();
        if only.as_ref() == Some(child) {
            only.take();
        }
        drop(only);
        if child.parent().is_some_and(|p| p == *self.upcast_ref::<gtk::Widget>()) {
            child.unparent();
        }
    }

    /// Lets this one fill everything, or gives all of them their places back.
    pub fn only(&self, child: Option<&gtk::Widget>) {
        self.imp().only.replace(child.cloned());
        self.queue_allocate();
    }

    /// Hears whenever it has another size.
    pub fn on_size(&self, f: impl Fn() + 'static) {
        self.imp().sized.replace(Some(Box::new(f)));
    }

    /// Draws this over everything that lies here.
    pub fn on_paint(&self, f: impl Fn(&gtk::Snapshot, f64, f64) + 'static) {
        self.imp().paint.replace(Some(Box::new(f)));
    }
}

/// Takes a view out of whatever holds it.
pub fn leave(widget: &gtk::Widget) {
    match widget.parent().and_then(|p| p.downcast::<Stage>().ok()) {
        Some(stage) => stage.remove(widget),
        None if widget.parent().is_some() => widget.unparent(),
        None => {}
    }
}
