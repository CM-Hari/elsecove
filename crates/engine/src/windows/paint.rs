//! Pictures as rows of pixels, and what the system's drawing makes of them.
use super::scene::{Kit, with_kit};
use crate::common::Place;
use std::rc::Rc;
use windows::{
    Win32::{
        Graphics::{
            Direct2D::{
                Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
                D2D1_BITMAP_OPTIONS, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
                D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_MAP_OPTIONS_READ, ID2D1Bitmap1,
                ID2D1DeviceContext, ID2D1SolidColorBrush,
            },
            DirectComposition::IDCompositionSurface,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::{
                CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA,
                GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapPaletteTypeCustom,
                WICDecodeMetadataCacheOnLoad,
            },
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream, STREAM_SEEK_SET, StructuredStorage::PROPBAG2},
            Variant::VARIANT,
        },
        UI::Shell::SHCreateMemStream,
    },
    core::{Error, Result},
};

/// Rows of blue, green, red and how solid it is, with the last one already multiplied in.
#[derive(Clone)]
pub(super) struct Bitmap {
    pub wide: u32,
    pub tall: u32,
    data: Rc<Vec<u8>>,
}

fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// All bytes of a stream, from its start.
pub(super) fn read(stream: &IStream) -> Result<Vec<u8>> {
    unsafe {
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let (mut all, mut part) = (Vec::new(), vec![0u8; 65536]);
        loop {
            let mut got = 0;
            stream.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut got)).ok()?;
            if got == 0 {
                return Ok(all);
            }
            all.extend_from_slice(&part[..got as usize]);
        }
    }
}

fn properties(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.,
        dpiY: 96.,
        bitmapOptions: options,
        ..Default::default()
    }
}

fn blank(pen: &ID2D1DeviceContext, wide: u32, tall: u32, options: D2D1_BITMAP_OPTIONS) -> Result<ID2D1Bitmap1> {
    unsafe { pen.CreateBitmap(D2D_SIZE_U { width: wide, height: tall }, None, 0, &properties(options)) }
}

pub(super) fn rect(p: Place) -> D2D_RECT_F {
    D2D_RECT_F { left: p.x as f32, top: p.y as f32, right: (p.x + p.width) as f32, bottom: (p.y + p.height) as f32 }
}

pub(super) fn colour(pen: &ID2D1DeviceContext, rgb: u32, a: f32) -> Result<ID2D1SolidColorBrush> {
    let part = |shift: u32| ((rgb >> shift) & 255) as f32 / 255.;
    unsafe { pen.CreateSolidColorBrush(&D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a }, None) }
}

impl Bitmap {
    /// Reads a picture as it comes in a file.
    pub fn open(bytes: &[u8]) -> Option<Self> {
        let get = || unsafe {
            let wic = wic()?;
            let stream = SHCreateMemStream(Some(bytes)).ok_or_else(Error::empty)?;
            let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)?.GetFrame(0)?;
            let usual = wic.CreateFormatConverter()?;
            usual.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
            let (mut wide, mut tall) = (0, 0);
            usual.GetSize(&mut wide, &mut tall)?;
            let mut data = vec![0u8; wide as usize * tall as usize * 4];
            usual.CopyPixels(std::ptr::null(), wide * 4, &mut data)?;
            Result::Ok(Self { wide, tall, data: Rc::new(data) })
        };
        get().ok().filter(|b| b.wide > 0 && b.tall > 0)
    }

    fn load(&self, pen: &ID2D1DeviceContext) -> Result<ID2D1Bitmap1> {
        let size = D2D_SIZE_U { width: self.wide, height: self.tall };
        unsafe { pen.CreateBitmap(size, Some(self.data.as_ptr().cast()), self.wide * 4, &properties(D2D1_BITMAP_OPTIONS_NONE)) }
    }

    fn put(&self, pen: &ID2D1DeviceContext, at: Place) -> Result<()> {
        let picture = self.load(pen)?;
        unsafe { pen.DrawBitmap(&picture, Some(&rect(at)), 1., D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) };
        Ok(())
    }

    /// Lays pictures over each other, the first at the bottom. All places are points of the result, which has `scale` pixels to a point.
    pub fn stack(layers: &[(&Self, Place)], width: f64, height: f64, scale: f64) -> Option<Self> {
        let (wide, tall) = ((width * scale).round().max(1.) as u32, (height * scale).round().max(1.) as u32);
        Self::drawn(wide, tall, |_, pen| {
            layers
                .iter()
                .try_for_each(|(picture, at)| picture.put(pen, Place { x: at.x * scale, y: at.y * scale, width: at.width * scale, height: at.height * scale }))
        })
    }

    /// A new picture of this many pixels, and what is drawn on it.
    pub fn drawn(wide: u32, tall: u32, draw: impl FnOnce(&Kit, &ID2D1DeviceContext) -> Result<()>) -> Option<Self> {
        let (wide, tall) = (wide.max(1), tall.max(1));
        with_kit(|kit| unsafe {
            let pen = kit.device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let to = blank(&pen, wide, tall, D2D1_BITMAP_OPTIONS_TARGET)?;
            pen.SetTarget(&to);
            pen.BeginDraw();
            pen.Clear(None);
            let drawn = draw(kit, &pen);
            pen.EndDraw(None, None)?;
            drawn?;
            let copy = blank(&pen, wide, tall, D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)?;
            copy.CopyFromBitmap(None, &to, None)?;
            let from = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let row = wide as usize * 4;
            let mut data = Vec::with_capacity(row * tall as usize);
            for y in 0..tall as usize {
                data.extend_from_slice(std::slice::from_raw_parts(from.bits.add(y * from.pitch as usize), row));
            }
            copy.Unmap()?;
            Ok(Self { wide, tall, data: Rc::new(data) })
        })
    }

    /// For the compositor, stretched to this many pixels.
    pub fn surface(&self, kit: &Kit, wide: f64, tall: f64) -> Result<IDCompositionSurface> {
        kit.surface(wide as u32, tall as u32, |pen, (x, y)| self.put(pen, Place { x: x.into(), y: y.into(), width: wide, height: tall }))
    }

    /// As a PNG, or as a JPEG of this quality.
    pub fn file(&self, jpeg: Option<f64>) -> Option<Vec<u8>> {
        let make = || unsafe {
            let (wic, stream) = (wic()?, SHCreateMemStream(None).ok_or_else(Error::empty)?);
            let kind = if jpeg.is_some() { &GUID_ContainerFormatJpeg } else { &GUID_ContainerFormatPng };
            let writer = wic.CreateEncoder(kind, std::ptr::null())?;
            writer.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut page, mut choices) = (None, None);
            writer.CreateNewFrame(&mut page, &mut choices)?;
            let page = page.ok_or_else(Error::empty)?;
            if let Some((quality, choices)) = jpeg.zip(choices.as_ref()) {
                let mut name: Vec<u16> = "ImageQuality".encode_utf16().chain([0]).collect();
                let bag = PROPBAG2 { pstrName: windows::core::PWSTR(name.as_mut_ptr()), ..Default::default() };
                choices.Write(1, &bag, &VARIANT::from(quality.clamp(0.01, 1.) as f32))?;
            }
            page.Initialize(choices.as_ref())?;
            page.SetSize(self.wide, self.tall)?;
            let mut how = if jpeg.is_some() { GUID_WICPixelFormat24bppBGR } else { GUID_WICPixelFormat32bppBGRA };
            page.SetPixelFormat(&mut how)?;
            // A JPEG has no see-through parts, so those become white.
            let white = jpeg.map(|_| {
                let on = |p: &[u8]| [0, 1, 2].map(|i| p[i].saturating_add(255 - p[3]));
                self.data.as_chunks::<4>().0.iter().flat_map(|p| on(p).into_iter().chain([255])).collect::<Vec<u8>>()
            });
            let data = white.as_ref().unwrap_or(&self.data);
            let from = wic.CreateBitmapFromMemory(self.wide, self.tall, &GUID_WICPixelFormat32bppPBGRA, self.wide * 4, data)?;
            page.WriteSource(&from, std::ptr::null())?;
            page.Commit()?;
            writer.Commit()?;
            read(&stream)
        };
        make().ok()
    }
}
