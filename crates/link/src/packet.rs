//! The packets on ssh's control socket: how they are put together and taken apart.
//! Two kinds share it. The first few are ssh's own greeting (PROTOCOL.mux), and after that every packet is a plain SSH channel message.

pub const HELLO: u32 = 1;
pub const ASK_PROXY: u32 = 0x1000_000f;
pub const PROXY: u32 = 0x8000_000f;

pub const OPEN: u8 = 90;
pub const CONFIRM: u8 = 91;
pub const OPEN_FAIL: u8 = 92;
pub const ADJUST: u8 = 93;
pub const DATA: u8 = 94;
pub const MORE: u8 = 95;
pub const EOF: u8 = 96;
pub const CLOSE: u8 = 97;
pub const REQUEST: u8 = 98;
pub const REQ_OK: u8 = 99;
pub const REQ_FAIL: u8 = 100;

/// The longest packet that is accepted. ssh never sends more than 256 KB at once.
pub const LONGEST: usize = 1 << 20;

/// A packet that is cut short, or whose lengths do not add up.
#[derive(Debug, PartialEq, Eq)]
pub struct Malformed;

/// Takes a packet apart from front to back. Nothing here can read past its end.
pub struct Parts<'a>(pub &'a [u8]);

impl<'a> Parts<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], Malformed> {
        let (first, rest) = self.0.split_at_checked(n).ok_or(Malformed)?;
        self.0 = rest;
        Ok(first)
    }

    pub fn byte(&mut self) -> Result<u8, Malformed> {
        let (&first, rest) = self.0.split_first().ok_or(Malformed)?;
        self.0 = rest;
        Ok(first)
    }

    pub fn number(&mut self) -> Result<u32, Malformed> {
        let (first, rest) = self.0.split_first_chunk::<4>().ok_or(Malformed)?;
        self.0 = rest;
        Ok(u32::from_be_bytes(*first))
    }

    pub fn text(&mut self) -> Result<&'a [u8], Malformed> {
        let n = self.number()?;
        self.bytes(n as usize)
    }

    /// Nothing may follow what was read.
    pub fn end(&self) -> Result<(), Malformed> {
        if self.0.is_empty() { Ok(()) } else { Err(Malformed) }
    }
}

/// The first whole packet in `data`, without its length. `None` means that more has to arrive first.
pub fn first(data: &[u8]) -> Result<Option<&[u8]>, Malformed> {
    let Some((length, rest)) = data.split_first_chunk::<4>() else { return Ok(None) };
    let n = u32::from_be_bytes(*length) as usize;
    if n > LONGEST { Err(Malformed) } else { Ok(rest.get(..n)) }
}

pub fn text(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

/// Adds one channel message to `out`. The zero is the padding length, which means nothing here.
pub fn put(out: &mut Vec<u8>, kind: u8, body: &[&[u8]]) {
    let n: usize = body.iter().map(|b| b.len()).sum();
    out.reserve(n + 6);
    out.extend_from_slice(&(n as u32 + 2).to_be_bytes());
    out.extend_from_slice(&[0, kind]);
    for b in body {
        out.extend_from_slice(b);
    }
}

/// The two packets that ask ssh to carry channel messages for us.
pub fn greeting() -> Vec<u8> {
    let mut out = Vec::new();
    for (what, value) in [(HELLO, 4u32), (ASK_PROXY, 0)] {
        out.extend_from_slice(&8u32.to_be_bytes());
        out.extend_from_slice(&what.to_be_bytes());
        out.extend_from_slice(&value.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_comes_back_as_it_went_in() {
        let mut out = Vec::new();
        put(&mut out, DATA, &[&7u32.to_be_bytes(), &[0, 0, 0, 2], b"hi"]);
        let mut p = Parts(first(&out).unwrap().unwrap());
        assert_eq!((p.byte(), p.byte(), p.number(), p.text(), p.end()), (Ok(0), Ok(DATA), Ok(7), Ok(&b"hi"[..]), Ok(())));
        assert_eq!(p.byte(), Err(Malformed));
    }

    #[test]
    fn lengths_that_lie_are_noticed() {
        assert_eq!(first(&[0, 0, 0]), Ok(None));
        assert_eq!(first(&[0, 0, 0, 2, 1]), Ok(None));
        assert_eq!(first(&[0xff, 0xff, 0xff, 0xf0]), Err(Malformed));
        assert_eq!(Parts(&[0, 0, 0, 9, 1]).text(), Err(Malformed));
        assert_eq!(Parts(&[0, 0, 0]).number(), Err(Malformed));
        assert_eq!(Parts(&[1]).end(), Err(Malformed));
    }
}
