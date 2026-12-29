//! Whose connection is it? The proxy listens on this computer, where any program could connect to it.
use std::net::SocketAddr;
use windows::Win32::{
    Foundation::{CloseHandle, STILL_ACTIVE},
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP_STATE_ESTAB, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_CLASS, TCP_TABLE_OWNER_PID_ALL,
        TCP_TABLE_OWNER_PID_CONNECTIONS,
    },
    Networking::WinSock::{AF_INET, AF_INET6},
    System::{
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
        Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

/// The engine's own program. Only it may make connections for a page.
const ENGINE: &str = "msedgewebview2.exe";

/// The system's table of TCP connections, in steps of four bytes: how many there are, and then the rows.
fn table(family: u16, which: TCP_TABLE_CLASS) -> Vec<u32> {
    let (mut size, mut room) = (0, Vec::<u32>::new());
    // The list may grow between asking how long it is and asking for it.
    for _ in 0..5 {
        let there = (!room.is_empty()).then(|| room.as_mut_ptr().cast());
        if unsafe { GetExtendedTcpTable(there, &mut size, false, family.into(), which, 0) } == 0 && !room.is_empty() {
            return room;
        }
        room = vec![0; size as usize / 4 + 256];
        size = room.len() as u32 * 4;
    }
    vec![0]
}

/// The rows of such a table. `T` is what the system says is in them, and is made of numbers only.
fn rows<T: Copy>(table: &[u32]) -> Vec<T> {
    let long = size_of::<T>() / 4;
    table[1..].chunks_exact(long).take(table[0] as usize).map(|r| unsafe { r.as_ptr().cast::<T>().read_unaligned() }).collect()
}

fn port(p: u32) -> u16 {
    u16::from_be(p as u16)
}

/// The process that has a connection from this port to that one, both on this computer.
fn owner(from: u16, to: u16) -> Option<u32> {
    let home = u32::from_ne_bytes([127, 0, 0, 1]);
    let all = rows::<MIB_TCPROW_OWNER_PID>(&table(AF_INET.0, TCP_TABLE_OWNER_PID_CONNECTIONS));
    let hit = all.iter().find(|r| {
        let ends = r.dwLocalAddr == home && r.dwRemoteAddr == home && port(r.dwLocalPort) == from && port(r.dwRemotePort) == to;
        ends && r.dwState == MIB_TCP_STATE_ESTAB.0 as u32
    });
    hit.map(|r| r.dwOwningPid)
}

/// Every TCP connection of this computer and every port that something listens on: here, there, the state as Windows counts them, and the number of the program.
pub fn sockets() -> Vec<(SocketAddr, SocketAddr, u32, u32)> {
    let v4 = |a: u32, p: u32| SocketAddr::from((a.to_ne_bytes(), port(p)));
    let v6 = |a: [u8; 16], p: u32| SocketAddr::from((a, port(p)));
    let old = rows::<MIB_TCPROW_OWNER_PID>(&table(AF_INET.0, TCP_TABLE_OWNER_PID_ALL));
    let new = rows::<MIB_TCP6ROW_OWNER_PID>(&table(AF_INET6.0, TCP_TABLE_OWNER_PID_ALL));
    let old = old.iter().map(|r| (v4(r.dwLocalAddr, r.dwLocalPort), v4(r.dwRemoteAddr, r.dwRemotePort), r.dwState, r.dwOwningPid));
    old.chain(new.iter().map(|r| (v6(r.ucLocalAddr, r.dwLocalPort), v6(r.ucRemoteAddr, r.dwRemotePort), r.dwState, r.dwOwningPid))).collect()
}

/// Who started a process, and the name of its program.
fn parent(pid: u32) -> Option<(u32, String)> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut more = Process32FirstW(all, &mut one).is_ok();
        while more && found.is_none() {
            if one.th32ProcessID == pid {
                let name = one.szExeFile.split(|c| *c == 0).next().unwrap_or_default();
                found = Some((one.th32ParentProcessID, String::from_utf16_lossy(name)));
            }
            more = Process32NextW(all, &mut one).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}

/// True when the process, or the engine's helper that it started for this, has a TCP connection from this port to that one, both on this computer.
pub fn owns(pid: i32, from: u16, to: u16) -> bool {
    let Some(pid) = u32::try_from(pid).ok().filter(|p| *p > 0) else { return false };
    let Some(owner) = owner(from, to) else { return false };
    // What this app starts itself is no page of its own, so its own children never count.
    owner == pid || (pid != std::process::id() && parent(owner).is_some_and(|(by, name)| by == pid && name.eq_ignore_ascii_case(ENGINE)))
}

/// Whether there is a process with this number. One that may not be looked at is there too.
pub(super) fn runs(pid: u32) -> bool {
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(one) => {
                let mut code = 0;
                let there = GetExitCodeProcess(one, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
                let _ = CloseHandle(one);
                there
            }
            Err(e) => e.code() == windows::Win32::Foundation::E_ACCESSDENIED,
        }
    }
}
