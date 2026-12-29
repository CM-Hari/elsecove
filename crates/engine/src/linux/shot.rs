//! Pictures of pages, and what is made of them.
use crate::common::Place;
use gtk::{
    cairo::{Context, Format, ImageSurface},
    gdk, gdk_pixbuf, glib,
    prelude::*,
};

/// A picture that was taken.
#[derive(Clone)]
pub struct Shot(pub(super) gdk::Texture);

fn pixels(of: &gdk::Texture) -> Option<ImageSurface> {
    let (w, h) = (of.width(), of.height());
    let step = Format::ARgb32.stride_for_width(u32::try_from(w).ok()?).ok()?;
    let mut data = vec![0u8; usize::try_from(step * h).ok()?];
    of.download(&mut data, usize::try_from(step).ok()?);
    ImageSurface::create_for_data(data, Format::ARgb32, w, h, step).ok()
}

fn texture(mut from: ImageSurface) -> Option<gdk::Texture> {
    let (w, h, step) = (from.width(), from.height(), usize::try_from(from.stride()).ok()?);
    from.flush();
    let data = glib::Bytes::from(&from.data().ok()?[..]);
    // How cairo keeps its pixels, on the processors Linux desktops have.
    Some(gdk::MemoryTexture::new(w, h, gdk::MemoryFormat::B8g8r8a8Premultiplied, &data, step).upcast())
}

fn draw(layers: &[(&gdk::Texture, Place)], width: f64, height: f64, scale: f64) -> Option<gdk::Texture> {
    let to = ImageSurface::create(Format::ARgb32, (width * scale).round().max(1.) as i32, (height * scale).round().max(1.) as i32).ok()?;
    let pen = Context::new(&to).ok()?;
    pen.scale(scale, scale);
    for (picture, at) in layers {
        pen.save().ok()?;
        pen.translate(at.x, at.y);
        pen.scale(at.width / f64::from(picture.width()), at.height / f64::from(picture.height()));
        pen.set_source_surface(pixels(picture)?, 0., 0.).ok()?;
        pen.source().set_filter(gtk::cairo::Filter::Good);
        pen.paint().ok()?;
        pen.restore().ok()?;
    }
    drop(pen);
    texture(to)
}

/// A part of a picture, `wide` pixels across. `k`: how many of its pixels go into one of the units that `part` is measured in.
pub(super) fn part(of: &gdk::Texture, part: Option<Place>, k: f64, wide: f64) -> Option<gdk::Texture> {
    let (w, h) = (f64::from(of.width()) / k, f64::from(of.height()) / k);
    let p = part.unwrap_or(Place { x: 0., y: 0., width: w, height: h });
    if p.width <= 0. || p.height <= 0. {
        return None;
    }
    if part.is_none() && (wide - f64::from(of.width())).abs() < 1. {
        return Some(of.clone());
    }
    draw(&[(of, Place { x: -p.x, y: -p.y, width: w, height: h })], p.width, p.height, wide / p.width)
}

pub(super) fn jpeg(of: &gdk::Texture, quality: f64) -> Option<Vec<u8>> {
    let mut from = pixels(of)?;
    let (w, h, step) = (from.width(), from.height(), usize::try_from(from.stride()).ok()?);
    let data = from.data().ok()?;
    let mut rgb = Vec::with_capacity(usize::try_from(w * h * 3).ok()?);
    // A JPEG has no see-through parts, so those become white.
    for row in data.chunks(step) {
        for p in row[..usize::try_from(w * 4).ok()?].chunks(4) {
            let on = |v: u8| v.saturating_add(255 - p[3]);
            rgb.extend([on(p[2]), on(p[1]), on(p[0])]);
        }
    }
    let picture = gdk_pixbuf::Pixbuf::from_bytes(&glib::Bytes::from_owned(rgb), gdk_pixbuf::Colorspace::Rgb, false, 8, w, h, w * 3);
    picture.save_to_bufferv("jpeg", &[("quality", &((quality * 100.).round().clamp(1., 100.) as u8).to_string())]).ok()
}

/// What a widget shows on the screen now, as a PNG.
pub(super) fn of_widget(widget: &gtk::Widget) -> Option<Vec<u8>> {
    let (w, h) = (f64::from(widget.width()), f64::from(widget.height()));
    let to = gtk::Snapshot::new();
    gtk::WidgetPaintable::new(Some(widget)).snapshot(&to, w, h);
    let picture = widget.native()?.renderer()?.render_texture(to.to_node()?, None);
    Some(picture.save_to_png_bytes().to_vec())
}

impl Shot {
    /// Lays pictures over each other, the first at the bottom. All places are points of the result, which has `scale` pixels to a point.
    pub fn stack(layers: &[(Shot, Place)], width: f64, height: f64, scale: f64) -> Option<Vec<u8>> {
        let all: Vec<_> = layers.iter().map(|(s, at)| (&s.0, *at)).collect();
        draw(&all, width, height, scale).map(|t| t.save_to_png_bytes().to_vec())
    }

    pub fn png(&self) -> Option<Vec<u8>> {
        Some(self.0.save_to_png_bytes().to_vec())
    }

    /// Smaller, for a picture that is only seen for a moment.
    pub fn jpeg(&self) -> Option<Vec<u8>> {
        jpeg(&self.0, 0.85)
    }
}
