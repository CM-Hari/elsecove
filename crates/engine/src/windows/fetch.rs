//! Fetches something for the app itself: no cookies, nothing kept, and no page involved.
use super::on_main;
use crate::Fetched;
use std::{
    ffi::c_void,
    time::{Duration, Instant},
};
use windows::{
    Win32::Networking::WinHttp::*,
    core::{HSTRING, PCWSTR, w},
};

/// More than this is not read. What the app fetches is small.
const MOST: usize = 64 << 20;

/// Closes what the system gave out.
struct Open(*mut c_void);

impl Open {
    fn new(it: *mut c_void) -> Option<Self> {
        (!it.is_null()).then_some(Self(it))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn get(address: &str, through: Option<u16>, patience: Duration) -> Option<Fetched> {
    let end = Instant::now() + patience;
    let wide: Vec<u16> = address.encode_utf16().collect();
    unsafe {
        // With lengths but no places it says where in the address each part is.
        let mut parts = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, ..Default::default() };
        (parts.dwHostNameLength, parts.dwUrlPathLength, parts.dwExtraInfoLength) = (u32::MAX, u32::MAX, u32::MAX);
        WinHttpCrackUrl(&wide, 0, &mut parts).ok()?;
        let text =
            |p: windows::core::PWSTR, n: u32| if p.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(p.0, n as usize)) };
        let host = text(parts.lpszHostName, parts.dwHostNameLength);
        let more = text(parts.lpszExtraInfo, parts.dwExtraInfoLength);
        let path = format!("{}{}", text(parts.lpszUrlPath, parts.dwUrlPathLength), more.split('#').next().unwrap_or(""));
        let session = match through {
            Some(port) => {
                let proxy = HSTRING::from(format!("127.0.0.1:{port}"));
                WinHttpOpen(PCWSTR::null(), WINHTTP_ACCESS_TYPE_NAMED_PROXY, &proxy, PCWSTR::null(), 0)
            }
            None => WinHttpOpen(PCWSTR::null(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0),
        };
        let session = Open::new(session)?;
        let most = i32::try_from(patience.as_millis().max(1)).unwrap_or(60_000);
        WinHttpSetTimeouts(session.0, most, most, most, most).ok()?;
        let server = Open::new(WinHttpConnect(session.0, &HSTRING::from(host), parts.nPort, 0))?;
        let flags = if parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let path = HSTRING::from(if path.is_empty() { "/" } else { &path });
        let request = Open::new(WinHttpOpenRequest(server.0, w!("GET"), &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        let set = |what: u32, to: u32| WinHttpSetOption(Some(request.0.cast_const()), what, Some(&to.to_ne_bytes()));
        // Nobody gets to know who is signed in to this computer.
        set(WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION).ok()?;
        let _ = set(WINHTTP_OPTION_DECOMPRESSION, WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE);
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        let (mut status, mut size) = (0u32, 4);
        let number = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        WinHttpQueryHeaders(request.0, number, PCWSTR::null(), Some((&raw mut status).cast()), &mut size, std::ptr::null_mut()).ok()?;
        let (mut kind, mut size) = ([0u16; 512], 1024);
        let named = WinHttpQueryHeaders(request.0, WINHTTP_QUERY_CONTENT_TYPE, PCWSTR::null(), Some(kind.as_mut_ptr().cast()), &mut size, std::ptr::null_mut());
        let kind = if named.is_ok() { String::from_utf16_lossy(&kind[..size as usize / 2]) } else { String::new() };
        let (mut body, mut part) = (Vec::new(), vec![0u8; 65536]);
        loop {
            let mut got = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut got).ok()?;
            if got == 0 {
                return Some(Fetched { status: u16::try_from(status).unwrap_or(0), kind, body });
            }
            body.extend_from_slice(&part[..got as usize]);
            if body.len() > MOST || Instant::now() > end {
                return None;
            }
        }
    }
}

/// `through`: the port of a proxy on this computer.
pub fn fetch(address: &str, through: Option<u16>, patience: Duration, done: impl FnOnce(Option<Fetched>) + Send + 'static) {
    let address = address.to_string();
    std::thread::spawn(move || {
        let got = get(&address, through, patience);
        on_main(move |_| done(got));
    });
}

/// Does this computer send its connections through a proxy? This may take some seconds.
pub fn has_proxy() -> bool {
    unsafe {
        let mut how = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
        if WinHttpGetIEProxyConfigForCurrentUser(&mut how).is_err() {
            return false;
        }
        let mut said = false;
        for text in [how.lpszAutoConfigUrl, how.lpszProxy, how.lpszProxyBypass] {
            if !text.is_null() {
                said |= text.0 != how.lpszProxyBypass.0 && !text.is_empty();
                windows::Win32::Foundation::GlobalFree(Some(windows::Win32::Foundation::HGLOBAL(text.0.cast()))).ok();
            }
        }
        // Looking for one by itself is how Windows is set from the start, so that alone says nothing. Only a network that really has one counts.
        said || how.fAutoDetect.as_bool() && {
            let mut found = windows::core::PWSTR::null();
            let there = WinHttpDetectAutoProxyConfigUrl(WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A, &mut found).is_ok();
            if !found.is_null() {
                windows::Win32::Foundation::GlobalFree(Some(windows::Win32::Foundation::HGLOBAL(found.0.cast()))).ok();
            }
            there
        }
    }
}
