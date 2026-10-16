//! The bridges on this host and the subnets routed through them (ADR-202 decision 3): a
//! connection whose remote address lies in one stays on a local network, a docker or podman
//! bridge or a libvirt network, and counts toward it rather than rising to the sky.
//!
//! A bridge is an interface under `/sys/class/net` with a `bridge` directory; its index,
//! `operstate` and name come from the same place. Its subnets are the routes through it in
//! the host's `/proc/net/route` and `/proc/net/ipv6_route`. Every one of these is readable by
//! any local user. The reads are bounded: at most [`MAX_INTERFACES`] interfaces listed,
//! [`MAX_ROUTE_BYTES`] of each route table, and the protocol's caps on bridges and subnets.

use std::{
    collections::BTreeMap,
    fs::File,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use procscape_protocol::{
    Bridge, Subnet,
    sky::{MAX_BRIDGES, MAX_IFNAME, MAX_SUBNETS},
};

use crate::procfs;

/// Most interfaces listed under `/sys/class/net`; a host with more has thousands of veths,
/// which are not bridges, and the bridges past them go unread.
pub const MAX_INTERFACES: usize = 4096;
/// Most bytes read from each route table.
pub const MAX_ROUTE_BYTES: usize = 1 << 20;
/// Most bytes read from one small `/sys` file.
const MAX_ATTR_BYTES: usize = 64;

/// Whether `name` can travel as an interface's name: at most [`MAX_IFNAME`] bytes, every one
/// a printable ASCII character. The kernel allows more, which is skipped rather than escaped.
fn sendable_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_IFNAME && name.bytes().all(|b| b.is_ascii_graphic())
}

/// Whether a route's subnet tells a bridge's network apart: not a default route, and not the
/// link-local or multicast ranges every IPv6 interface carries alike.
fn telling(subnet: Subnet) -> bool {
    if subnet.prefix == 0 {
        return false;
    }
    match subnet.addr {
        IpAddr::V4(_) => true,
        IpAddr::V6(a) => {
            let first = a.segments()[0];
            first & 0xffc0 != 0xfe80 && first & 0xff00 != 0xff00
        }
    }
}

/// Parses a 32-bit word as `/proc/net/route` prints it: the native value of network-order
/// bytes.
fn route_word(field: &str) -> Option<[u8; 4]> {
    if field.len() != 8 {
        return None;
    }
    Some(u32::from_str_radix(field, 16).ok()?.to_ne_bytes())
}

/// The IPv4 routes in `/proc/net/route`: `Iface Destination Gateway Flags RefCnt Use Metric
/// Mask ...`, each as its interface and subnet. Rows that do not parse, the header among them,
/// are skipped.
pub fn parse_route(text: &[u8]) -> Vec<(String, Subnet)> {
    String::from_utf8_lossy(text)
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let (iface, dest, mask) = (fields.first()?, fields.get(1)?, fields.get(7)?);
            let (dest, mask) = (route_word(dest)?, route_word(mask)?);
            let ones = u32::from_be_bytes(mask).leading_ones();
            // A mask is contiguous ones; anything else is no subnet.
            if u32::from_be_bytes(mask).count_ones() != ones {
                return None;
            }
            Some((
                (*iface).to_owned(),
                Subnet {
                    addr: IpAddr::V4(Ipv4Addr::from(dest)),
                    prefix: u8::try_from(ones).ok()?,
                },
            ))
        })
        .collect()
}

/// The IPv6 routes in `/proc/net/ipv6_route`: `dest prefix src src_prefix next_hop metric
/// refcnt use flags iface`, the addresses as 32 hex digits in network order. Rows that do not
/// parse are skipped.
pub fn parse_ipv6_route(text: &[u8]) -> Vec<(String, Subnet)> {
    String::from_utf8_lossy(text)
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() != 10 || fields[0].len() != 32 || fields[1].len() != 2 {
                return None;
            }
            let addr = u128::from_str_radix(fields[0], 16).ok()?;
            let prefix = u8::from_str_radix(fields[1], 16).ok()?;
            if prefix > 128 {
                return None;
            }
            Some((
                fields[9].to_owned(),
                Subnet {
                    addr: IpAddr::V6(Ipv6Addr::from(addr)),
                    prefix,
                },
            ))
        })
        .collect()
}

/// One interface under `/sys/class/net` as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    /// Its name.
    pub name: String,
    /// Its index.
    pub index: u32,
    /// Whether it has a `bridge` directory.
    pub bridge: bool,
    /// Whether its `operstate` reads `up`.
    pub up: bool,
}

/// The bridges among `interfaces`, each with the telling subnets `routes` send through it,
/// distinct and sorted, at most [`MAX_SUBNETS`]; at most [`MAX_BRIDGES`] bridges, sorted by
/// index.
pub fn assemble(interfaces: &[Interface], routes: &[(String, Subnet)]) -> Vec<Bridge> {
    let mut bridges: BTreeMap<u32, Bridge> = interfaces
        .iter()
        .filter(|i| i.bridge && sendable_name(&i.name))
        .map(|i| {
            (
                i.index,
                Bridge {
                    index: i.index,
                    name: i.name.clone(),
                    subnets: Vec::new(),
                    up: i.up,
                },
            )
        })
        .collect();
    let by_name: BTreeMap<String, u32> = bridges
        .values()
        .map(|b| (b.name.clone(), b.index))
        .collect();
    for (iface, subnet) in routes {
        if let Some(index) = by_name.get(iface.as_str())
            && telling(*subnet)
            && let Some(bridge) = bridges.get_mut(index)
        {
            bridge.subnets.push(*subnet);
        }
    }
    bridges
        .into_values()
        .take(MAX_BRIDGES)
        .map(|mut b| {
            b.subnets.sort_unstable();
            b.subnets.dedup();
            b.subnets.truncate(MAX_SUBNETS);
            b
        })
        .collect()
}

/// Reads a small `/sys` file as trimmed text.
fn read_attr(path: &str, buf: &mut Vec<u8>) -> Option<String> {
    procfs::read_file(File::open(path).ok()?, buf, MAX_ATTR_BYTES).ok()?;
    Some(String::from_utf8_lossy(buf).trim().to_owned())
}

/// Lists the interfaces under `/sys/class/net`, at most [`MAX_INTERFACES`], with whether
/// each is a bridge. An interface that vanishes mid-read is skipped.
fn read_interfaces(buf: &mut Vec<u8>) -> Vec<Interface> {
    let Ok(dir) = std::fs::read_dir("/sys/class/net") else {
        return Vec::new();
    };
    dir.filter_map(Result::ok)
        .take(MAX_INTERFACES)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if !sendable_name(&name) {
                return None;
            }
            let base = format!("/sys/class/net/{name}");
            let bridge = std::fs::metadata(format!("{base}/bridge")).is_ok_and(|m| m.is_dir());
            if !bridge {
                return None;
            }
            let index = read_attr(&format!("{base}/ifindex"), buf)?.parse().ok()?;
            let up = read_attr(&format!("{base}/operstate"), buf).as_deref() == Some("up");
            Some(Interface {
                name,
                index,
                bridge,
                up,
            })
        })
        .collect()
}

/// Reads a route table, at most [`MAX_ROUTE_BYTES`] cut at its last whole row.
fn read_routes(path: &str, buf: &mut Vec<u8>) -> Option<()> {
    let longer = procfs::read_file(File::open(path).ok()?, buf, MAX_ROUTE_BYTES).ok()?;
    if longer {
        let whole = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        buf.truncate(whole);
    }
    Some(())
}

/// The bridges on this host as its `/sys/class/net` and route tables show them now.
pub fn read() -> Vec<Bridge> {
    let mut buf = Vec::new();
    let interfaces = read_interfaces(&mut buf);
    if interfaces.is_empty() {
        return Vec::new();
    }
    let mut routes = Vec::new();
    if read_routes("/proc/net/route", &mut buf).is_some() {
        routes.extend(parse_route(&buf));
    }
    if read_routes("/proc/net/ipv6_route", &mut buf).is_some() {
        routes.extend(parse_ipv6_route(&buf));
    }
    assemble(&interfaces, &routes)
}

/// The first bridge whose subnets hold `addr`, by index.
pub fn holding(bridges: &[Bridge], addr: IpAddr) -> Option<u32> {
    bridges
        .iter()
        .find(|b| b.subnets.iter().any(|s| s.contains(addr)))
        .map(|b| b.index)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTE: &[u8] = b"\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
enp5s0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
enp5s0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0
docker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0
virbr0\t007AA8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0
virbr0\t007AA8C0\t00000000\t0001\t0\t0\t0\t00FF00FF\t0\t0\t0
broken\tZZZZZZZZ\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0
";

    const IPV6_ROUTE: &[u8] = b"\
fd000000000000010000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001  docker0
fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001  docker0
ff000000000000000000000000000000 08 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001  docker0
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003  enp5s0
fd00000000000001 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001  short
";

    fn iface(name: &str, index: u32, bridge: bool, up: bool) -> Interface {
        Interface {
            name: name.into(),
            index,
            bridge,
            up,
        }
    }

    #[test]
    fn should_parse_ipv4_routes_with_their_prefix_and_skip_what_does_not_parse() {
        let routes = parse_route(ROUTE);
        assert_eq!(
            routes.len(),
            4,
            "the header, a broken row and a holed mask go"
        );
        let docker = &routes[2];
        assert_eq!(docker.0, "docker0");
        assert_eq!(
            docker.1,
            Subnet {
                addr: IpAddr::V4(Ipv4Addr::new(172, 17, 0, 0)),
                prefix: 16
            }
        );
        assert_eq!(routes[0].1.prefix, 0, "the default route parses");
    }

    #[test]
    fn should_parse_ipv6_routes_with_their_prefix_and_skip_what_does_not_parse() {
        let routes = parse_ipv6_route(IPV6_ROUTE);
        assert_eq!(routes.len(), 4, "a short address goes");
        assert_eq!(routes[0].0, "docker0");
        assert_eq!(
            routes[0].1,
            Subnet {
                addr: IpAddr::V6("fd00:0:0:1::".parse().unwrap()),
                prefix: 64
            }
        );
    }

    #[test]
    fn should_survive_any_truncation_of_either_table() {
        for n in 0..ROUTE.len() {
            parse_route(&ROUTE[..n]);
        }
        for n in 0..IPV6_ROUTE.len() {
            parse_ipv6_route(&IPV6_ROUTE[..n]);
        }
        assert!(parse_route(&[0xff; 4096]).is_empty());
        assert!(parse_ipv6_route(&[b' '; 4096]).is_empty());
    }

    #[test]
    fn should_give_each_bridge_its_telling_subnets_and_nothing_to_other_interfaces() {
        let mut routes = parse_route(ROUTE);
        routes.extend(parse_ipv6_route(IPV6_ROUTE));
        let interfaces = [
            iface("enp5s0", 2, false, true),
            iface("docker0", 4, true, false),
            iface("virbr0", 3, true, true),
            iface("bad name", 9, true, true),
        ];
        let bridges = assemble(&interfaces, &routes);
        let names: Vec<&str> = bridges.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(
            names,
            ["virbr0", "docker0"],
            "by index; an unsendable name skipped"
        );
        let docker = &bridges[1];
        assert!(!docker.up);
        assert_eq!(
            docker.subnets,
            [
                Subnet {
                    addr: IpAddr::V4(Ipv4Addr::new(172, 17, 0, 0)),
                    prefix: 16
                },
                Subnet {
                    addr: IpAddr::V6("fd00:0:0:1::".parse().unwrap()),
                    prefix: 64
                },
            ],
            "link-local and multicast routes tell no bridge apart"
        );
        assert_eq!(
            holding(&bridges, IpAddr::V4(Ipv4Addr::new(172, 17, 0, 3))),
            Some(4)
        );
        assert_eq!(
            holding(&bridges, IpAddr::V4(Ipv4Addr::new(192, 168, 1, 9))),
            None,
            "the uplink's subnet is no bridge's"
        );
    }

    #[test]
    fn should_cap_bridges_and_subnets() {
        let interfaces: Vec<Interface> = (0..200)
            .map(|n| iface(&format!("br-{n}"), n, true, true))
            .collect();
        let routes: Vec<(String, Subnet)> = (0..40u8)
            .map(|n| {
                (
                    "br-0".to_owned(),
                    Subnet {
                        addr: IpAddr::V4(Ipv4Addr::new(10, n, 0, 0)),
                        prefix: 16,
                    },
                )
            })
            .collect();
        let bridges = assemble(&interfaces, &routes);
        assert_eq!(bridges.len(), MAX_BRIDGES);
        assert_eq!(bridges[0].subnets.len(), MAX_SUBNETS);
    }

    #[test]
    fn should_read_this_hosts_bridges_without_failing() {
        for bridge in read() {
            assert!(sendable_name(&bridge.name));
            assert!(bridge.subnets.len() <= MAX_SUBNETS);
        }
    }
}
