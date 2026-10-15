//! One `NETLINK_SOCK_DIAG` dump of the unix sockets in the collector's network namespace,
//! with each connected socket's peer inode (`sock_diag(7)`, ADR-200 decision 2).
//!
//! The request and replies are encoded and decoded here by hand, over a rustix netlink
//! socket. Every length the kernel supplies is checked against what was received before it
//! is used, so a truncated or malformed reply ends the dump with an error, never a panic.

use std::{io, time::Duration};

use rustix::net::{
    AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType,
    netlink::{self, SocketAddrNetlink},
    sockopt::{self, Timeout},
};

/// One unix socket from the dump.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UnixSocket {
    /// Its inode.
    pub inode: u64,
    /// Its peer's inode, for a connected socket.
    pub peer: Option<u64>,
    /// Whether it is in state `LISTEN`.
    pub listening: bool,
}

/// The dump's outcome.
#[derive(Debug, Default)]
pub struct UnixDump {
    /// Every socket read.
    pub sockets: Vec<UnixSocket>,
    /// More sockets than the limit; the rest were left out.
    pub cut: bool,
}

/// Most sockets read from one dump (ADR-200 decision 6).
pub const MAX_SOCKETS: usize = 1 << 20;
/// Most datagrams read from one dump, a bound on the loop should the kernel never say done.
const MAX_DATAGRAMS: usize = 1 << 16;
/// Receive buffer; the kernel fills each dump datagram to at most about 32 KiB.
const RECV_BUFFER: usize = 64 << 10;
/// A dump that stalls this long is abandoned.
const RECV_TIMEOUT: Duration = Duration::from_secs(1);

const NLMSG_HDRLEN: usize = 16;
const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
const NLM_F_REQUEST: u16 = 0x1;
const NLM_F_DUMP: u16 = 0x300;
const SOCK_DIAG_BY_FAMILY: u16 = 20;
const AF_UNIX: u8 = 1;
const UDIAG_SHOW_PEER: u32 = 0x4;
const UNIX_DIAG_PEER: u16 = 2;
const UNIX_DIAG_MSG_LEN: usize = 16;
const TCP_LISTEN: u8 = 10;
const NLA_HDRLEN: usize = 4;
const NLA_TYPE_MASK: u16 = 0x3fff;

/// Netlink lengths are padded to four bytes.
fn align(len: usize) -> Option<usize> {
    len.checked_add(3).map(|l| l & !3)
}

/// The dump request: a netlink header and a `unix_diag_req` asking for every state with
/// peers.
pub fn request(seq: u32) -> [u8; 40] {
    let mut out = [0; 40];
    out[0..4].copy_from_slice(&40u32.to_ne_bytes());
    out[4..6].copy_from_slice(&SOCK_DIAG_BY_FAMILY.to_ne_bytes());
    out[6..8].copy_from_slice(&(NLM_F_REQUEST | NLM_F_DUMP).to_ne_bytes());
    out[8..12].copy_from_slice(&seq.to_ne_bytes());
    // nlmsg_pid 0; then unix_diag_req: family, protocol, pad, states, ino, show, cookie.
    out[16] = AF_UNIX;
    out[20..24].copy_from_slice(&u32::MAX.to_ne_bytes());
    out[28..32].copy_from_slice(&UDIAG_SHOW_PEER.to_ne_bytes());
    out
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_ne_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn malformed(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("sock_diag: {what}"))
}

/// Parses one `unix_diag_msg` with its attributes.
fn parse_socket(payload: &[u8]) -> io::Result<UnixSocket> {
    if payload.len() < UNIX_DIAG_MSG_LEN {
        return Err(malformed("short unix_diag_msg"));
    }
    let state = payload[2];
    let inode = u32_at(payload, 4).ok_or_else(|| malformed("short unix_diag_msg"))?;
    let mut peer = None;
    let mut at = UNIX_DIAG_MSG_LEN;
    while at + NLA_HDRLEN <= payload.len() {
        let len = usize::from(u16_at(payload, at).unwrap_or(0));
        let kind = u16_at(payload, at + 2).unwrap_or(0) & NLA_TYPE_MASK;
        if len < NLA_HDRLEN || at + len > payload.len() {
            return Err(malformed("attribute overruns its message"));
        }
        if kind == UNIX_DIAG_PEER {
            let value = u32_at(payload, at + NLA_HDRLEN)
                .filter(|_| len >= NLA_HDRLEN + 4)
                .ok_or_else(|| malformed("short peer attribute"))?;
            peer = (value != 0).then_some(u64::from(value));
        }
        at = align(at + len).ok_or_else(|| malformed("attribute length"))?;
    }
    Ok(UnixSocket {
        inode: u64::from(inode),
        peer,
        listening: state == TCP_LISTEN,
    })
}

/// Parses one datagram of replies to the dump numbered `seq`, appending sockets to `out`
/// until it holds `limit`. Returns whether the dump is done: the kernel said so, or the
/// limit was reached (`cut` is then set).
///
/// # Errors
/// A message that overruns the datagram, a malformed socket, or an error the kernel
/// reported.
pub fn parse_datagram(
    datagram: &[u8],
    seq: u32,
    out: &mut UnixDump,
    limit: usize,
) -> io::Result<bool> {
    let mut at = 0;
    while at + NLMSG_HDRLEN <= datagram.len() {
        let len = u32_at(datagram, at).map_or(0, |l| l as usize);
        let kind = u16_at(datagram, at + 4).unwrap_or(0);
        let msg_seq = u32_at(datagram, at + 8).unwrap_or(0);
        if len < NLMSG_HDRLEN || len > datagram.len() - at {
            return Err(malformed("message overruns its datagram"));
        }
        let payload = &datagram[at + NLMSG_HDRLEN..at + len];
        if msg_seq == seq {
            match kind {
                // The dump's status: zero, or the negative errno that ended it early.
                NLMSG_DONE => {
                    let status = u32_at(payload, 0).map_or(0, u32::cast_signed);
                    if status < 0 {
                        let errno = status.checked_neg().unwrap_or(i32::MAX);
                        return Err(io::Error::from_raw_os_error(errno));
                    }
                    return Ok(true);
                }
                NLMSG_ERROR => {
                    let code = u32_at(payload, 0).map_or(i32::MIN, u32::cast_signed);
                    if code != 0 {
                        let errno = code.checked_neg().unwrap_or(i32::MAX);
                        return Err(io::Error::from_raw_os_error(errno));
                    }
                }
                SOCK_DIAG_BY_FAMILY => {
                    if out.sockets.len() >= limit {
                        out.cut = true;
                        return Ok(true);
                    }
                    out.sockets.push(parse_socket(payload)?);
                }
                // NLMSG_NOOP and anything else carry nothing for a dump.
                _ => {}
            }
        }
        at = match align(len) {
            Some(next) => at + next,
            None => break,
        };
    }
    Ok(false)
}

/// Dumps every unix socket in this network namespace, at most [`MAX_SOCKETS`].
///
/// # Errors
/// The socket could not be opened or used, the kernel refused the dump, or a reply was
/// malformed.
pub fn dump_unix() -> io::Result<UnixDump> {
    let fd = rustix::net::socket_with(
        AddressFamily::NETLINK,
        SocketType::RAW,
        SocketFlags::CLOEXEC,
        Some(netlink::SOCK_DIAG),
    )?;
    sockopt::set_socket_timeout(&fd, Timeout::Recv, Some(RECV_TIMEOUT))?;
    rustix::net::bind(&fd, &SocketAddrNetlink::new(0, 0))?;
    let kernel = SocketAddrNetlink::new(0, 0);
    let seq = std::process::id();
    rustix::net::sendto(&fd, &request(seq), SendFlags::empty(), &kernel)?;

    let mut buf = vec![0u8; RECV_BUFFER];
    let mut dump = UnixDump::default();
    for _ in 0..MAX_DATAGRAMS {
        // MSG_TRUNC makes the kernel report a datagram's whole length, so one longer than
        // the buffer is caught rather than parsed cut short.
        let (got, full, from) = rustix::net::recvfrom(&fd, &mut buf[..], RecvFlags::TRUNC)?;
        if full > got {
            return Err(malformed("datagram larger than the buffer"));
        }
        // Only the kernel answers a dump; anything else is not read.
        let from_kernel = from
            .and_then(|a| SocketAddrNetlink::try_from(a).ok())
            .is_some_and(|a| a.pid() == 0);
        if !from_kernel {
            continue;
        }
        if parse_datagram(&buf[..got], seq, &mut dump, MAX_SOCKETS)? {
            return Ok(dump);
        }
    }
    Err(malformed("dump did not end"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A netlink message of `kind` numbered `seq` around `payload`, padded.
    fn message(kind: u16, seq: u32, payload: &[u8]) -> Vec<u8> {
        let len = u32::try_from(NLMSG_HDRLEN + payload.len()).unwrap();
        let mut out = Vec::new();
        out.extend_from_slice(&len.to_ne_bytes());
        out.extend_from_slice(&kind.to_ne_bytes());
        out.extend_from_slice(&0u16.to_ne_bytes());
        out.extend_from_slice(&seq.to_ne_bytes());
        out.extend_from_slice(&0u32.to_ne_bytes());
        out.extend_from_slice(payload);
        while out.len() % 4 != 0 {
            out.push(0);
        }
        out
    }

    /// A `unix_diag_msg` for `inode` in `state`, with a peer attribute when given.
    fn socket(inode: u32, state: u8, peer: Option<u32>) -> Vec<u8> {
        let mut out = vec![AF_UNIX, 1, state, 0];
        out.extend_from_slice(&inode.to_ne_bytes());
        out.extend_from_slice(&[0; 8]);
        if let Some(peer) = peer {
            out.extend_from_slice(&8u16.to_ne_bytes());
            out.extend_from_slice(&UNIX_DIAG_PEER.to_ne_bytes());
            out.extend_from_slice(&peer.to_ne_bytes());
        }
        out
    }

    fn parse(datagram: &[u8]) -> io::Result<(bool, UnixDump)> {
        let mut dump = UnixDump::default();
        let done = parse_datagram(datagram, 7, &mut dump, MAX_SOCKETS)?;
        Ok((done, dump))
    }

    #[test]
    fn should_encode_a_dump_request_for_every_state_with_peers() {
        let req = request(9);
        assert_eq!(u32_at(&req, 0), Some(40));
        assert_eq!(u16_at(&req, 4), Some(SOCK_DIAG_BY_FAMILY));
        assert_eq!(u16_at(&req, 6), Some(NLM_F_REQUEST | NLM_F_DUMP));
        assert_eq!(u32_at(&req, 8), Some(9));
        assert_eq!(req[16], AF_UNIX);
        assert_eq!(u32_at(&req, 20), Some(u32::MAX));
        assert_eq!(u32_at(&req, 28), Some(UDIAG_SHOW_PEER));
    }

    #[test]
    fn should_decode_sockets_peers_and_listeners_until_done() {
        let mut datagram = message(SOCK_DIAG_BY_FAMILY, 7, &socket(100, 1, Some(101)));
        datagram.extend(message(
            SOCK_DIAG_BY_FAMILY,
            7,
            &socket(200, TCP_LISTEN, None),
        ));
        datagram.extend(message(SOCK_DIAG_BY_FAMILY, 8, &socket(300, 1, None)));
        let (done, dump) = parse(&datagram).unwrap();
        assert!(!done);
        assert_eq!(
            dump.sockets,
            [
                UnixSocket {
                    inode: 100,
                    peer: Some(101),
                    listening: false
                },
                UnixSocket {
                    inode: 200,
                    peer: None,
                    listening: true
                },
            ],
            "another dump's message is not read"
        );
        assert!(parse(&message(NLMSG_DONE, 7, &[0; 4])).unwrap().0);
        assert!(
            parse(&message(NLMSG_DONE, 7, &[])).unwrap().0,
            "no status: done"
        );
        let interrupted = parse(&message(NLMSG_DONE, 7, &(-4i32).to_ne_bytes()));
        assert_eq!(
            interrupted.unwrap_err().raw_os_error(),
            Some(4),
            "a failed dump"
        );
    }

    #[test]
    fn should_report_the_kernels_error() {
        let err = parse(&message(NLMSG_ERROR, 7, &(-13i32).to_ne_bytes())).unwrap_err();
        assert_eq!(err.raw_os_error(), Some(13));
        let ack = parse(&message(NLMSG_ERROR, 7, &0i32.to_ne_bytes())).unwrap();
        assert!(!ack.0, "an acknowledgement is not an error");
        assert!(parse(&message(NLMSG_ERROR, 7, &[])).is_err(), "no code");
    }

    #[test]
    fn should_stop_at_the_socket_limit() {
        let mut datagram = Vec::new();
        for inode in 1..=3 {
            datagram.extend(message(SOCK_DIAG_BY_FAMILY, 7, &socket(inode, 1, None)));
        }
        let mut dump = UnixDump::default();
        assert!(parse_datagram(&datagram, 7, &mut dump, 2).unwrap());
        assert_eq!(dump.sockets.len(), 2);
        assert!(dump.cut);
    }

    #[test]
    fn should_refuse_truncated_and_malformed_replies_without_panicking() {
        let good = message(SOCK_DIAG_BY_FAMILY, 7, &socket(100, 1, Some(101)));
        // Every truncation either parses what is whole or fails; none panics.
        for n in 0..good.len() {
            let _ = parse(&good[..n]);
        }
        assert!(parse(&good[..good.len() - 1]).is_err(), "message overruns");

        let mut huge = good.clone();
        huge[0..4].copy_from_slice(&u32::MAX.to_ne_bytes());
        assert!(parse(&huge).is_err(), "length past the datagram");
        let mut tiny = good.clone();
        tiny[0..4].copy_from_slice(&3u32.to_ne_bytes());
        assert!(parse(&tiny).is_err(), "length below a header");

        let mut short_msg = socket(100, 1, None);
        short_msg.truncate(10);
        assert!(parse(&message(SOCK_DIAG_BY_FAMILY, 7, &short_msg)).is_err());

        let mut bad_attr = socket(100, 1, None);
        bad_attr.extend_from_slice(&200u16.to_ne_bytes());
        bad_attr.extend_from_slice(&UNIX_DIAG_PEER.to_ne_bytes());
        assert!(parse(&message(SOCK_DIAG_BY_FAMILY, 7, &bad_attr)).is_err());

        let mut zero_attr = socket(100, 1, None);
        zero_attr.extend_from_slice(&[0; 4]);
        assert!(parse(&message(SOCK_DIAG_BY_FAMILY, 7, &zero_attr)).is_err());

        let mut short_peer = socket(100, 1, None);
        short_peer.extend_from_slice(&6u16.to_ne_bytes());
        short_peer.extend_from_slice(&UNIX_DIAG_PEER.to_ne_bytes());
        short_peer.extend_from_slice(&[1, 0]);
        assert!(parse(&message(SOCK_DIAG_BY_FAMILY, 7, &short_peer)).is_err());

        assert!(parse(&[0xff; 4096]).is_err());
    }

    #[test]
    fn should_dump_this_namespaces_unix_sockets_unprivileged() {
        let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
        let inode =
            |s: &std::os::unix::net::UnixStream| rustix::fs::fstat(s).map(|st| st.st_ino).unwrap();
        let (ia, ib) = (inode(&a), inode(&b));
        let dump = match dump_unix() {
            Ok(dump) => dump,
            Err(e) => {
                eprintln!("skipped: sock_diag unavailable here: {e}");
                return;
            }
        };
        assert!(
            dump.sockets
                .iter()
                .any(|s| s.inode == ia && s.peer == Some(ib)),
            "the pair's peer is reported"
        );
    }
}
