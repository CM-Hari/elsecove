//! A line to other programs on this computer that only your own account can use.
use std::{ffi::c_void, io};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
            GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::{HSTRING, PWSTR},
};

/// Your account, as Windows writes it.
fn me() -> windows::core::Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let (mut room, mut size) = ([0u64; 32], 0);
        let got = GetTokenInformation(token, TokenUser, Some(room.as_mut_ptr().cast::<c_void>()), size_of_val(&room) as u32, &mut size);
        let _ = CloseHandle(token);
        got?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*room.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text)?;
        let name = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(name?)
    }
}

/// One end of a line with this name, waiting for a program. `first`: there must be none with that name yet, so nobody else can have made it.
pub fn private_pipe(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    let rights = HSTRING::from(format!("D:P(A;;GA;;;{})", me().map_err(io::Error::other)?));
    unsafe {
        let mut about = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&rights, SDDL_REVISION_1, &mut about, None).map_err(io::Error::other)?;
        let mut how = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: about.0, bInheritHandle: false.into() };
        let made = ServerOptions::new().first_pipe_instance(first).reject_remote_clients(true).create_with_security_attributes_raw(name, (&raw mut how).cast());
        LocalFree(Some(HLOCAL(about.0)));
        made
    }
}
