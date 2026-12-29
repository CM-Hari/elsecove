//! Whose connection is it? The proxy listens on this Mac, where any program could connect to it.
use std::ffi::{c_int, c_void};

unsafe extern "C" {
    fn proc_pidinfo(pid: c_int, flavor: c_int, arg: u64, buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_pidfdinfo(pid: c_int, fd: c_int, flavor: c_int, buffer: *mut c_void, size: c_int) -> c_int;
}

// From <sys/proc_info.h>. The layout is part of the Mac's public interface; the places were printed with offsetof.
const LIST: c_int = 1;
const SOCKET: c_int = 3;
const IS_SOCKET: u32 = 2;
const IS_TCP: i32 = 2;
const SIZE: usize = 792;
const KIND: usize = 256;
const FAR: usize = 264;
const NEAR: usize = 268;

/// True when the process has a TCP connection from this port to that one, both on this Mac.
pub fn owns(pid: i32, from: u16, to: u16) -> bool {
    if pid <= 0 {
        return false;
    }
    let mut list = vec![0u8; 8 * 512];
    let used = loop {
        let got = unsafe { proc_pidinfo(pid, LIST, 0, list.as_mut_ptr().cast(), list.len() as c_int) };
        let got = usize::try_from(got).unwrap_or(0);
        if got < list.len() {
            break got;
        }
        list.resize(list.len() * 2, 0);
    };
    let int = |b: &[u8], at: usize| i32::from_ne_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    list[..used].as_chunks::<8>().0.iter().filter(|e| int(*e, 4) as u32 == IS_SOCKET).any(|e| {
        let mut info = [0u8; SIZE];
        let got = unsafe { proc_pidfdinfo(pid, int(e, 0), SOCKET, info.as_mut_ptr().cast(), SIZE as c_int) };
        // The ports are in network order, in the first half of an int.
        let port = |at: usize| u16::from_be_bytes([info[at], info[at + 1]]);
        got as usize == SIZE && int(&info, KIND) == IS_TCP && port(NEAR) == from && port(FAR) == to
    })
}
