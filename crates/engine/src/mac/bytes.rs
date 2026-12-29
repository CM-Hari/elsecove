//! Bytes that came from a server, as something that can be read: unpacked, and as text.
use objc2::{AnyThread, msg_send, rc::Retained};
use objc2_foundation::{NSData, NSString};
use std::ffi::c_void;

#[link(name = "compression")]
unsafe extern "C" {
    fn compression_decode_buffer(to: *mut u8, room: usize, from: *const u8, size: usize, scratch: *mut c_void, how: u32) -> usize;
}

/// What a server packed with `gzip` or `deflate`. Nothing when it is broken, or larger than `most`.
pub fn unpack(bytes: &[u8], how: &str, most: usize) -> Option<Vec<u8>> {
    const DEFLATE: u32 = 0x205;
    let inside = match how {
        "gzip" | "x-gzip" => bytes.get(gzip_head(bytes)?..)?,
        // Said to have a head of two bytes, but some servers leave it out.
        "deflate" => match bytes {
            [a, b, rest @ ..] if a & 15 == 8 && (u16::from(*a) << 8 | u16::from(*b)) % 31 == 0 => rest,
            all => all,
        },
        _ => return None,
    };
    let mut out = vec![0; most + 1];
    // Safe: both sides are given with their real sizes.
    let n = unsafe { compression_decode_buffer(out.as_mut_ptr(), out.len(), inside.as_ptr(), inside.len(), std::ptr::null_mut(), DEFLATE) };
    if n > most || (n == 0 && inside.len() > 10) {
        return None;
    }
    out.truncate(n);
    out.shrink_to_fit();
    Some(out)
}

/// How long the head of a gzip file is.
fn gzip_head(b: &[u8]) -> Option<usize> {
    let flags = *b.get(3).filter(|_| b.starts_with(&[0x1f, 0x8b, 8]))?;
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + usize::from(*b.get(at)?) + (usize::from(*b.get(at + 1)?) << 8);
    }
    for _ in 0..(flags >> 3 & 1) + (flags >> 4 & 1) {
        at += b.get(at..)?.iter().position(|c| *c == 0)? + 1;
    }
    Some(at + if flags & 2 != 0 { 2 } else { 0 })
}

/// Bytes as text, in the way of writing that the server names. Nothing when that name is not known or the bytes do not fit it.
pub fn decode(bytes: &[u8], way: &str) -> Option<String> {
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringConvertIANACharSetNameToEncoding(name: *const c_void) -> u32;
        fn CFStringConvertEncodingToNSStringEncoding(way: u32) -> usize;
    }
    // On the web these all mean the same one.
    let way = if ["iso-8859-1", "latin1", "us-ascii", "ascii"].contains(&way.to_ascii_lowercase().as_str()) { "windows-1252" } else { way };
    let name = NSString::from_str(way);
    // Safe: an NSString is a CFString, and the numbers are only passed on.
    let number = unsafe {
        match CFStringConvertIANACharSetNameToEncoding(Retained::as_ptr(&name).cast()) {
            u32::MAX => return None,
            n => CFStringConvertEncodingToNSStringEncoding(n),
        }
    };
    let text: Option<Retained<NSString>> = unsafe { msg_send![NSString::alloc(), initWithData: &*NSData::with_bytes(bytes), encoding: number] };
    text.map(|t| t.to_string())
}
