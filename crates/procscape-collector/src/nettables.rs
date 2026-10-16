//! Parses a network namespace's TCP and UDP tables, `/proc/PID/net/{tcp,tcp6,udp,udp6}`
//! (`proc_pid_net(5)`), for pairing sockets on this host and placing the rest (ADR-200
//! decisions 2, 3 and 9).
//!
//! Addresses are kept as the bytes their hex spells and compared as such. Only the remote
//! address of a connection off the host is sent, as an endpoint (ADR-202 decision 1). The kernel prints each 32-bit word of an address as the native-endian value of its
//! network-order bytes, so reading a word back as native and taking its bytes gives the
//! address in network order on any host.

use std::{
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use procscape_protocol::{PortProto, PortScope};

/// An address as a table prints it, IPv4-mapped IPv6 reduced to IPv4.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Addr {
    /// An IPv4 address, network order.
    V4([u8; 4]),
    /// An IPv6 address, network order.
    V6([u8; 16]),
}

impl fmt::Debug for Addr {
    /// Addresses are not logged; tests compare them by value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::V4(_) => f.write_str("V4(..)"),
            Self::V6(_) => f.write_str("V6(..)"),
        }
    }
}

impl Addr {
    /// `0.0.0.0` or `::`.
    pub fn is_wildcard(self) -> bool {
        match self {
            Self::V4(b) => b == [0; 4],
            Self::V6(b) => b == [0; 16],
        }
    }

    /// `127.0.0.0/8` or `::1`.
    pub fn is_loopback(self) -> bool {
        match self {
            Self::V4(b) => b[0] == 127,
            Self::V6(b) => b == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
        }
    }

    /// The address as it travels in an endpoint.
    pub fn ip(self) -> IpAddr {
        match self {
            Self::V4(b) => IpAddr::V4(Ipv4Addr::from(b)),
            Self::V6(b) => IpAddr::V6(Ipv6Addr::from(b)),
        }
    }

    /// The wildcard of this address's family.
    pub fn wildcard(self) -> Self {
        match self {
            Self::V4(_) => Self::V4([0; 4]),
            Self::V6(_) => Self::V6([0; 16]),
        }
    }

    /// Where a socket bound here listens.
    pub fn scope(self) -> PortScope {
        if self.is_loopback() {
            PortScope::Loopback
        } else if self.is_wildcard() {
            PortScope::Any
        } else {
            PortScope::Specific
        }
    }

    /// Reduces `::ffff:a.b.c.d` to `a.b.c.d`, so a v6 socket talking to a v4 one pairs.
    fn reduced(self) -> Self {
        match self {
            Self::V6(b) if b[..10] == [0; 10] && b[10..12] == [0xff, 0xff] => {
                Self::V4([b[12], b[13], b[14], b[15]])
            }
            other => other,
        }
    }
}

/// An address and port.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Endpoint {
    /// The address.
    pub addr: Addr,
    /// The port.
    pub port: u16,
}

impl Endpoint {
    /// No address and port zero: an unconnected socket's remote end.
    pub fn is_unset(self) -> bool {
        self.port == 0 && self.addr.is_wildcard()
    }
}

/// TCP's `LISTEN` state as the tables print it.
pub const TCP_LISTEN: u8 = 0x0a;

/// One row of a table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Row {
    /// The table it came from.
    pub proto: PortProto,
    /// Local address and port.
    pub local: Endpoint,
    /// Remote address and port; unset for a listening or unconnected socket.
    pub remote: Endpoint,
    /// Socket state (`st`).
    pub state: u8,
    /// Socket inode; zero for a socket no process holds.
    pub inode: u64,
}

impl Row {
    /// Whether it is a TCP row.
    pub fn is_tcp(&self) -> bool {
        matches!(self.proto, PortProto::Tcp | PortProto::Tcp6)
    }

    /// A TCP socket in `LISTEN`, or a bound UDP socket with no remote end, which receives
    /// on its port as a server does.
    pub fn is_listening(&self) -> bool {
        if self.is_tcp() {
            self.state == TCP_LISTEN
        } else {
            self.remote.is_unset()
        }
    }
}

fn hex_u32(text: &[u8]) -> Option<u32> {
    if text.len() != 8 {
        return None;
    }
    u32::from_str_radix(std::str::from_utf8(text).ok()?, 16).ok()
}

/// Parses `ADDR:PORT` as the kernel prints it: eight hex digits for IPv4, thirty-two for
/// IPv6, then four for the port.
fn parse_endpoint(field: &[u8]) -> Option<Endpoint> {
    let colon = field.iter().position(|&b| b == b':')?;
    let (addr, port) = (&field[..colon], &field[colon + 1..]);
    if port.len() != 4 {
        return None;
    }
    let port = u16::from_str_radix(std::str::from_utf8(port).ok()?, 16).ok()?;
    let addr = match addr.len() {
        8 => Addr::V4(hex_u32(addr)?.to_ne_bytes()),
        32 => {
            let mut bytes = [0; 16];
            for (word, out) in addr.chunks_exact(8).zip(bytes.chunks_exact_mut(4)) {
                out.copy_from_slice(&hex_u32(word)?.to_ne_bytes());
            }
            Addr::V6(bytes)
        }
        _ => return None,
    };
    Some(Endpoint {
        addr: addr.reduced(),
        port,
    })
}

/// Parses one row: `sl local rem st tx:rx tr:when retrnsmt uid timeout inode ...`.
fn parse_row(proto: PortProto, line: &[u8]) -> Option<Row> {
    let mut fields = line
        .split(u8::is_ascii_whitespace)
        .filter(|f| !f.is_empty());
    let _slot = fields.next()?;
    let local = parse_endpoint(fields.next()?)?;
    let remote = parse_endpoint(fields.next()?)?;
    let state = fields.next()?;
    if state.len() != 2 {
        return None;
    }
    let state = u8::from_str_radix(std::str::from_utf8(state).ok()?, 16).ok()?;
    let inode = fields.nth(5)?;
    Some(Row {
        proto,
        local,
        remote,
        state,
        inode: std::str::from_utf8(inode).ok()?.parse().ok()?,
    })
}

/// Parses a whole table. The header and any row it does not understand are skipped, so
/// a truncated or hostile table yields only the rows that parse.
pub fn parse_table(proto: PortProto, text: &[u8]) -> Vec<Row> {
    text.split(|&b| b == b'\n')
        .filter_map(|line| parse_row(proto, line))
        .collect()
}

/// One network namespace's four tables as a scan read them.
#[derive(Clone, Debug, Default)]
pub struct NsTables {
    /// Inode of the namespace.
    pub netns: u64,
    /// Every row parsed.
    pub rows: Vec<Row>,
    /// A table was cut at its limit, or left unread when the scan's table bytes ran out.
    pub cut: bool,
}

/// The four tables, each with its file name under `/proc/PID/net/`.
pub const TABLES: [(PortProto, &str); 4] = [
    (PortProto::Tcp, "tcp"),
    (PortProto::Tcp6, "tcp6"),
    (PortProto::Udp, "udp"),
    (PortProto::Udp6, "udp6"),
];

#[cfg(test)]
mod tests {
    use super::*;

    const TCP: &[u8] = b"\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 3500007F:0035 00000000:0000 0A 00000000:00000000 00:00000000 00000000   193        0 19720 1 0000000000000000 100 0 0 10 0
   1: 0100007F:A1B2 0100007F:1F90 01 00000000:00000000 00:00000000 00000000  1000        0 5555 1 0000000000000000 20 4 30 10 -1
   2: 0100007F:1F90 0100007F:A1B2 01 00000000:00000000 00:00000000 00000000  1000        0 5556 1 0000000000000000 20 4 30 10 -1
   3: 0100007F:1F90 0100007F:A1B3 06 00000000:00000000 03:00000123 00000000     0        0 0 3 0000000000000000
";

    #[test]
    fn should_parse_listening_connected_and_holderless_rows() {
        let rows = parse_table(PortProto::Tcp, TCP);
        assert_eq!(rows.len(), 4, "the header is skipped");
        let resolver = rows[0];
        assert!(resolver.is_listening());
        assert_eq!(resolver.local.addr, Addr::V4([127, 0, 0, 53]));
        assert_eq!(resolver.local.port, 53);
        assert_eq!(resolver.local.addr.scope(), PortScope::Loopback);
        assert_eq!(resolver.inode, 19720);
        let (client, server) = (rows[1], rows[2]);
        assert!(!client.is_listening());
        assert_eq!((client.local, client.remote), (server.remote, server.local));
        assert_eq!(rows[3].inode, 0, "TIME_WAIT has no holder");
    }

    #[test]
    fn should_reduce_ipv4_mapped_ipv6_addresses() {
        let tcp6 = b"\
   0: 00000000000000000000000000000000:0016 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 900 1
   1: 0000000000000000FFFF00000100007F:1F90 0000000000000000FFFF00000100007F:A1B2 01 00000000:00000000 00:00000000 00000000  1000        0 901 1
   2: 00000000000000000000000001000000:0277 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 902 1
";
        let rows = parse_table(PortProto::Tcp6, tcp6);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].local.addr.scope(), PortScope::Any);
        assert_eq!(rows[1].local.addr, Addr::V4([127, 0, 0, 1]), "mapped");
        assert_eq!(rows[2].local.addr.scope(), PortScope::Loopback, "::1");
    }

    #[test]
    fn should_tell_unconnected_udp_from_connected() {
        let udp = b"\
  783: 00000000:14E9 00000000:0000 07 00000000:00000000 00:00000000 00000000  1000        0 31 2 0000000000000000 0
  784: 0100007F:D431 3500007F:0035 01 00000000:00000000 00:00000000 00000000  1000        0 32 2 0000000000000000 0
";
        let rows = parse_table(PortProto::Udp, udp);
        assert!(rows[0].is_listening(), "bound, unconnected");
        assert!(!rows[1].is_listening(), "connected");
    }

    #[test]
    fn should_skip_truncated_and_malformed_rows_without_panicking() {
        let good = b"   0: 0100007F:0035 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 77 1\n";
        for n in 0..good.len() {
            assert!(parse_table(PortProto::Tcp, &good[..n]).len() <= 1);
        }
        let control = b"0: 0100007F:0035 00000000:0000 0A a b c d e 77";
        assert_eq!(parse_table(PortProto::Tcp, control).len(), 1, "control");
        let cases: Vec<Vec<u8>> = vec![
            b"0: 0100007F:0035".to_vec(),
            b"0: 0100007:0035 00000000:0000 0A a b c d e 77".to_vec(),
            b"0: 0100007F:035 00000000:0000 0A a b c d e 77".to_vec(),
            b"0: ZZ00007F:0035 00000000:0000 0A a b c d e 77".to_vec(),
            b"0: 0100007F:0035 00000000:0000 0A a b c d e -77".to_vec(),
            b"0: 0100007F:0035 00000000:0000 0AF a b c d e 77".to_vec(),
            b"0: 0100007F0035 00000000:0000 0A a b c d e 77".to_vec(),
            b"0: \xff\xfe:0035 00000000:0000 0A a b c d e 77".to_vec(),
            vec![b':'; 4096],
            vec![0xff; 4096],
        ];
        for case in &cases {
            assert!(parse_table(PortProto::Tcp, case).is_empty(), "{case:?}");
        }
        assert_eq!(parse_table(PortProto::Tcp, good).len(), 1);
    }
}
