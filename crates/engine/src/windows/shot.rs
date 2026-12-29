//! Pictures of pages, and what is made of them.
use super::paint::Bitmap;
use crate::common::Place;

/// A picture that was taken.
#[derive(Clone)]
pub struct Shot(pub(super) Bitmap);

/// A part of a picture, `wide` pixels across. `k`: how many of its pixels go into one of the units that `part` is measured in.
pub(super) fn part(of: &Bitmap, part: Option<Place>, k: f64, wide: f64) -> Option<Bitmap> {
    let (w, h) = (f64::from(of.wide) / k, f64::from(of.tall) / k);
    let p = part.unwrap_or(Place { x: 0., y: 0., width: w, height: h });
    if p.width <= 0. || p.height <= 0. {
        return None;
    }
    if part.is_none() && (wide - f64::from(of.wide)).abs() < 1. {
        return Some(of.clone());
    }
    Bitmap::stack(&[(of, Place { x: -p.x, y: -p.y, width: w, height: h })], p.width, p.height, wide / p.width)
}

impl Shot {
    /// Lays pictures over each other, the first at the bottom. All places are points of the result, which has `scale` pixels to a point.
    pub fn stack(layers: &[(Shot, Place)], width: f64, height: f64, scale: f64) -> Option<Vec<u8>> {
        let all: Vec<_> = layers.iter().map(|(s, at)| (&s.0, *at)).collect();
        Bitmap::stack(&all, width, height, scale)?.file(None)
    }

    pub fn png(&self) -> Option<Vec<u8>> {
        self.0.file(None)
    }

    /// Smaller, for a picture that is only seen for a moment.
    pub fn jpeg(&self) -> Option<Vec<u8>> {
        self.0.file(Some(0.85))
    }
}
