//! Whose connection is it? The proxy listens on this computer, where any program could connect to it.
use std::fs;

/// True when the process has a TCP connection from this port to that one, both on this computer.
pub fn owns(pid: i32, from: u16, to: u16) -> bool {
    if pid <= 0 {
        return false;
    }
    // The kernel writes an address as hex, with the port after it: 0100007F:1F90
    let ours = |a: &str| a.ends_with("0100007F") || a == "00000000000000000000000001000000";
    let end = |text: &str, port: u16| text.rsplit_once(':').is_some_and(|(a, p)| ours(a) && u16::from_str_radix(p, 16) == Ok(port));
    let sockets: Vec<String> = ["tcp", "tcp6"]
        .iter()
        .filter_map(|kind| fs::read_to_string(format!("/proc/{pid}/net/{kind}")).ok())
        .flat_map(|all| {
            let hit = |line: &str| {
                let f: Vec<&str> = line.split_whitespace().collect();
                (f.len() > 9 && end(f[1], from) && end(f[2], to) && f[9] != "0").then(|| format!("socket:[{}]", f[9]))
            };
            all.lines().skip(1).filter_map(hit).collect::<Vec<_>>()
        })
        .collect();
    // The list is the same for every process, so what counts is who holds the socket.
    !sockets.is_empty()
        && fs::read_dir(format!("/proc/{pid}/fd"))
            .is_ok_and(|all| all.flatten().filter_map(|e| fs::read_link(e.path()).ok()).any(|l| sockets.iter().any(|s| l.as_os_str() == s.as_str())))
}
