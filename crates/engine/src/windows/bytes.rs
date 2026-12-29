//! Bytes that came from a server, as something that can be read: unpacked, and as text.
use encoding_rs::Encoding;
use miniz_oxide::inflate::{decompress_to_vec_with_limit, decompress_to_vec_zlib_with_limit};

/// What stands before the packed part of a gzip file.
fn head(bytes: &[u8]) -> Option<usize> {
    let [0x1f, 0x8b, 8, flags, ..] = *bytes else { return None };
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + usize::from(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
    }
    // A name and a remark, each up to a zero.
    for bit in [8, 16] {
        if flags & bit != 0 {
            at += bytes.get(at..)?.iter().position(|b| *b == 0)? + 1;
        }
    }
    Some(at + if flags & 2 != 0 { 2 } else { 0 })
}

/// What a server packed with `gzip` or `deflate`. Nothing when it is broken, or larger than `most`.
pub fn unpack(bytes: &[u8], how: &str, most: usize) -> Option<Vec<u8>> {
    match how {
        "gzip" | "x-gzip" => decompress_to_vec_with_limit(bytes.get(head(bytes)?..)?, most).ok(),
        // Said to have a head of two bytes, but some servers leave it out.
        "deflate" => decompress_to_vec_zlib_with_limit(bytes, most).or_else(|_| decompress_to_vec_with_limit(bytes, most)).ok(),
        _ => None,
    }
}

/// Bytes as text, in the way of writing that the server names. Nothing when that name is not known or the bytes do not fit it.
pub fn decode(bytes: &[u8], way: &str) -> Option<String> {
    Encoding::for_label(way.as_bytes())?.decode_without_bom_handling_and_without_replacement(bytes).map(|t| t.into_owned())
}
