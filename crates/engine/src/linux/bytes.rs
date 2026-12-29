//! Bytes that came from a server, as something that can be read: unpacked, and as text.
use gtk::{gio, gio::prelude::*, glib};

/// What a server packed with `gzip` or `deflate`. Nothing when it is broken, or larger than `most`.
pub fn unpack(bytes: &[u8], how: &str, most: usize) -> Option<Vec<u8>> {
    let kinds: &[gio::ZlibCompressorFormat] = match how {
        "gzip" | "x-gzip" => &[gio::ZlibCompressorFormat::Gzip],
        // Said to have a head of two bytes, but some servers leave it out.
        "deflate" => &[gio::ZlibCompressorFormat::Zlib, gio::ZlibCompressorFormat::Raw],
        _ => return None,
    };
    kinds.iter().find_map(|kind| {
        let from = gio::MemoryInputStream::from_bytes(&glib::Bytes::from(bytes));
        let through = gio::ConverterInputStream::new(&from, &gio::ZlibDecompressor::new(*kind));
        let mut out = Vec::new();
        loop {
            let part = through.read_bytes(65536, None::<&gio::Cancellable>).ok()?;
            if part.is_empty() {
                return Some(out);
            }
            out.extend_from_slice(&part);
            if out.len() > most {
                return None;
            }
        }
    })
}

/// Bytes as text, in the way of writing that the server names. Nothing when that name is not known or the bytes do not fit it.
pub fn decode(bytes: &[u8], way: &str) -> Option<String> {
    // On the web these all mean the same one.
    let way = if ["iso-8859-1", "latin1", "us-ascii", "ascii"].contains(&way.to_ascii_lowercase().as_str()) { "windows-1252" } else { way };
    let (text, _) = glib::convert(bytes, "UTF-8", way).ok()?;
    String::from_utf8(text.to_vec()).ok()
}
