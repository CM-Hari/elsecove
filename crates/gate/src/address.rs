//! What kind of address is this? Everything the rules know about IP addresses is here.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Not an address at all.
    Invalid,
    /// Where clouds hand out the logins of a server, and link-local addresses.
    Metadata,
    Loopback,
    Private,
    Public,
}

impl Class {
    pub fn name(self) -> &'static str {
        match self {
            Class::Invalid => "invalid",
            Class::Metadata => "metadata",
            Class::Loopback => "loopback",
            Class::Private => "private",
            Class::Public => "public",
        }
    }
}

type Net4 = (u32, u32);
type Net6 = (u128, u32);

const fn four(a: u8, b: u8, c: u8, d: u8, bits: u32) -> Net4 {
    (u32::from_be_bytes([a, b, c, d]), bits)
}

/// Every IPv6 range below is told apart by its first two groups.
const fn six(first: u16, second: u16, bits: u32) -> Net6 {
    (((first as u128) << 112) | ((second as u128) << 96), bits)
}

const METADATA_4: &[Net4] = &[four(169, 254, 0, 0, 16), four(100, 100, 100, 200, 32), four(168, 63, 129, 16, 32), four(192, 0, 0, 192, 32)];
const METADATA_6: &[Net6] = &[six(0xfe80, 0, 10), six(0xfd00, 0xec2, 32), six(0xfd20, 0xce, 32)];
const LOOPBACK_4: &[Net4] = &[four(127, 0, 0, 0, 8)];
const NOT_PUBLIC_4: &[Net4] = &[
    four(0, 0, 0, 0, 8),
    four(10, 0, 0, 0, 8),
    four(100, 64, 0, 0, 10),
    four(127, 0, 0, 0, 8),
    four(169, 254, 0, 0, 16),
    four(172, 16, 0, 0, 12),
    four(192, 0, 0, 0, 24),
    four(192, 0, 2, 0, 24),
    four(192, 88, 99, 0, 24),
    four(192, 168, 0, 0, 16),
    four(198, 18, 0, 0, 15),
    four(198, 51, 100, 0, 24),
    four(203, 0, 113, 0, 24),
    four(224, 0, 0, 0, 3),
];
const GLOBAL_6: &[Net6] = &[six(0x2000, 0, 3)];
/// Includes the tunnels that carry an IPv4 address inside.
const NOT_PUBLIC_6: &[Net6] = &[six(0x2001, 0, 23), six(0x2001, 0xdb8, 32), six(0x2002, 0, 16), six(0x3fff, 0, 20)];

// Only ranges that are certainly nearby count here. Others, such as 198.18.0.0/15 and 64:ff9b::/96, are how some VPNs and mobile networks reach ordinary sites.
const HERE_4: &[Net4] = &[four(127, 0, 0, 0, 8), four(0, 0, 0, 0, 32)];
const HERE_6: &[Net6] = &[(0, 127)];
const AROUND_4: &[Net4] = &[four(10, 0, 0, 0, 8), four(172, 16, 0, 0, 12), four(192, 168, 0, 0, 16), four(169, 254, 0, 0, 16), four(100, 64, 0, 0, 10)];
const AROUND_6: &[Net6] = &[six(0xfc00, 0, 7), six(0xfe80, 0, 10)];

fn within(ip: IpAddr, nets4: &[Net4], nets6: &[Net6]) -> bool {
    match ip {
        IpAddr::V4(a) => nets4.iter().any(|&(net, bits)| (a.to_bits() ^ net).checked_shr(32 - bits).unwrap_or(0) == 0),
        IpAddr::V6(a) => nets6.iter().any(|&(net, bits)| (a.to_bits() ^ net).checked_shr(128 - bits).unwrap_or(0) == 0),
    }
}

/// An IPv4 address written as an IPv6 one, back in its usual form. Anything else stays as it is.
pub fn plain(text: &str) -> String {
    let bare = text.split('%').next().unwrap_or(""); // the network card some systems name after a link-local address
    match bare.parse::<Ipv6Addr>().ok().and_then(|a| a.to_ipv4_mapped()) {
        Some(v4) => v4.to_string(),
        None => bare.to_owned(),
    }
}

/// Reads an address in any spelling. An IPv4 address hidden in an IPv6 one comes out as IPv4, so that both spellings are the same address.
pub fn read(text: &str) -> Option<IpAddr> {
    plain(text).parse().ok()
}

/// One address has many spellings in IPv6. This is the one that browsers use.
pub fn spell(a: Ipv6Addr) -> String {
    let groups = a.segments();
    let (mut from, mut most) = (0, 0);
    let mut i = 0;
    while i < 8 {
        let run = groups[i..].iter().take_while(|&&g| g == 0).count();
        if run > most {
            (from, most) = (i, run);
        }
        i += run.max(1);
    }
    let write = |part: &[u16]| part.iter().map(|g| format!("{g:x}")).collect::<Vec<_>>().join(":");
    if most < 2 { write(&groups) } else { format!("{}::{}", write(&groups[..from]), write(&groups[from + most..])) }
}

/// The spelling that is compared. What is not an IPv6 address stays as it is.
pub fn short(text: &str) -> String {
    match text.parse::<IpAddr>() {
        Ok(IpAddr::V6(a)) => spell(a),
        _ => text.to_owned(),
    }
}

pub fn class_of(ip: IpAddr) -> Class {
    let ip = ip.to_canonical();
    if within(ip, METADATA_4, METADATA_6) {
        return Class::Metadata;
    }
    if within(ip, LOOPBACK_4, &[]) || ip == IpAddr::V6(Ipv6Addr::LOCALHOST) {
        return Class::Loopback;
    }
    let public = match ip {
        IpAddr::V4(_) => !within(ip, NOT_PUBLIC_4, &[]),
        IpAddr::V6(_) => within(ip, &[], GLOBAL_6) && !within(ip, &[], NOT_PUBLIC_6),
    };
    if public { Class::Public } else { Class::Private }
}

pub fn classify(text: &str) -> Class {
    read(text).map_or(Class::Invalid, class_of)
}

/// How close an address is to the computer that asks: 2 that computer itself, 1 the network around it, 0 the internet. None if it is not an address.
pub fn closeness(text: &str) -> Option<u8> {
    let ip = read(text)?;
    Some(if within(ip, HERE_4, HERE_6) || within(ip, METADATA_4, METADATA_6) {
        2
    } else if within(ip, AROUND_4, AROUND_6) {
        1
    } else {
        0
    })
}

/// Takes the brackets off an IPv6 address.
pub fn unbracket(host: &str) -> &str {
    let host = host.strip_prefix('[').unwrap_or(host);
    host.strip_suffix(']').unwrap_or(host)
}

/// `localhost` and every name under it.
pub fn is_local_name(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    let mut labels = host.rsplit('.');
    labels.next().is_some_and(|last| last.eq_ignore_ascii_case("localhost")) && labels.all(|l| !l.is_empty())
}

pub fn is_loopback_host(host: &str) -> bool {
    is_local_name(host) || classify(unbracket(host)) == Class::Loopback
}

/// The number that an old spelling such as `0x7f.1` or `2130706433` stands for. Browsers still accept these, so they must be understood here too.
/// None: this is a name. Some(None): it can only be meant as an address, and is a wrong one.
pub fn old_spelling(host: &str) -> Option<Option<Ipv4Addr>> {
    let mut parts: Vec<&str> = host.split('.').collect();
    if parts.len() > 1 && parts.last() == Some(&"") {
        parts.pop();
    }
    let last = parts.last()?;
    let number = |p: &str| -> Option<u64> {
        if p.is_empty() {
            return None;
        }
        let (digits, base) = match p.strip_prefix("0x").or_else(|| p.strip_prefix("0X")) {
            Some(rest) => (rest, 16),
            None if p.len() > 1 && p.starts_with('0') => (&p[1..], 8),
            None => (p, 10),
        };
        // No real number is this large, so where it stops does not matter as long as it stays too large.
        digits.chars().try_fold(0u64, |n, c| Some((n * u64::from(base) + u64::from(c.to_digit(base)?)).min(1 << 40)))
    };
    if !(!last.is_empty() && last.bytes().all(|b| b.is_ascii_digit())) && number(last).is_none() {
        return None;
    }
    let read = || {
        let numbers = parts.iter().map(|p| number(p)).collect::<Option<Vec<_>>>()?;
        let (&end, front) = numbers.split_last()?;
        if front.len() > 3 || front.iter().any(|&n| n > 255) || end >= 1 << (8 * (4 - front.len())) {
            return None;
        }
        let high = front.iter().enumerate().fold(0u64, |all, (i, n)| all | n << (8 * (3 - i)));
        u32::try_from(high | end).ok().map(Ipv4Addr::from_bits)
    };
    Some(read())
}
