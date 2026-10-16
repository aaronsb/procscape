//! What processes' connections off the host reach, and the local networks that keep some of
//! them on the ground (ADR-202 decisions 1 to 3 and 6).
//!
//! An endpoint is a far end as the kernel printed it: a protocol, a remote address and a
//! port. A **service** endpoint's port is the remote port a process here connected to; a
//! **client** endpoint is a remote address that connected to a port served here, keyed by
//! the local port it reached, since the client's own port changes with every connection.
//! Endpoints live in one table that every process connected to them shares, each with an id
//! the collector keeps while any connection uses it. No host name, path or inode travels,
//! and no name is ever looked up.
//!
//! A connection whose remote address lies in a local bridge's subnet (a docker or podman
//! bridge, a libvirt network) is no endpoint: it counts toward that bridge, which travels as
//! a [`Bridge`] with its name and the subnets routed through it.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// Most entries in the endpoint table (ADR-202 decision 2).
pub const MAX_ENDPOINTS: usize = 4096;
/// Most endpoints one process carries; [`crate::Ends::endpoints_left`] counts the rest.
pub const MAX_ENDPOINTS_PER_PROCESS: usize = 64;
/// Most bridges the collector sends. A host has a handful; the cap bounds what one with
/// hundreds of container networks costs.
pub const MAX_BRIDGES: usize = 64;
/// Most subnets one bridge carries.
pub const MAX_SUBNETS: usize = 8;
/// Longest interface name the kernel allows, without its terminating zero (`IFNAMSIZ` − 1).
pub const MAX_IFNAME: usize = 15;
/// The most bytes one [`Endpoint`] encodes to: an id, its role and transport, an IPv6
/// address and a port.
pub const MAX_ENDPOINT_BYTES: usize = 27;

/// The transport an endpoint is reached over; `tcp6` and `udp6` rows reduce to these, since
/// the address says which family.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Transport {
    /// TCP.
    Tcp,
    /// UDP.
    Udp,
}

impl Transport {
    /// Its name, as in `tcp 203.0.113.7:443`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }
}

/// Which side of a connection the far end is (ADR-202 decision 1).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Role {
    /// A remote address and port that a process here connected to.
    Service,
    /// A remote address connected to a port some process here listens on.
    Client,
}

/// What identifies an endpoint.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct EndpointKey {
    /// Service or client.
    pub role: Role,
    /// TCP or UDP.
    pub transport: Transport,
    /// The remote address, IPv4-mapped IPv6 reduced to IPv4.
    pub addr: IpAddr,
    /// A service's remote port, or the local port a client reached.
    pub port: u16,
}

impl EndpointKey {
    /// Its label, as the kernel reports it and nothing more (ADR-305 §4):
    /// `tcp 203.0.113.7:443`, `tcp [2001:db8::1]:443`, or for a client
    /// `client 198.51.100.20 -> tcp/22`.
    #[must_use]
    pub fn label(&self) -> String {
        match (self.role, self.addr) {
            (Role::Service, IpAddr::V4(a)) => {
                format!("{} {a}:{}", self.transport.label(), self.port)
            }
            (Role::Service, IpAddr::V6(a)) => {
                format!("{} [{a}]:{}", self.transport.label(), self.port)
            }
            (Role::Client, addr) => {
                format!("client {addr} -> {}/{}", self.transport.label(), self.port)
            }
        }
    }
}

/// One entry of the endpoint table.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Endpoint {
    /// Its id, kept while any connection uses it.
    pub id: u32,
    /// What it is.
    pub key: EndpointKey,
}

/// A process's connections to one endpoint.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EndpointCount {
    /// The endpoint's id in the table.
    pub id: u32,
    /// The process's connections to it, each holder of an inherited socket counting it.
    pub count: u32,
}

/// A network routed through a bridge: an address and a prefix length.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Subnet {
    /// The network's address.
    pub addr: IpAddr,
    /// Its prefix length.
    pub prefix: u8,
}

impl Subnet {
    /// Whether `addr` lies in this subnet; an address of the other family never does.
    #[must_use]
    pub fn contains(&self, addr: IpAddr) -> bool {
        match (self.addr, addr) {
            (IpAddr::V4(net), IpAddr::V4(a)) => {
                let bits = u32::from(self.prefix.min(32));
                let mask = u32::MAX.checked_shl(32 - bits).unwrap_or(0);
                u32::from(net) & mask == u32::from(a) & mask
            }
            (IpAddr::V6(net), IpAddr::V6(a)) => {
                let bits = u32::from(self.prefix.min(128));
                let mask = u128::MAX.checked_shl(128 - bits).unwrap_or(0);
                u128::from(net) & mask == u128::from(a) & mask
            }
            _ => false,
        }
    }
}

/// A bridge on this host: a network joining namespaces here (ADR-202 decision 3).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Bridge {
    /// Its interface index, which processes' bridged counts name.
    pub index: u32,
    /// Its interface name, at most [`MAX_IFNAME`] bytes.
    pub name: String,
    /// The subnets the host routes through it, at most [`MAX_SUBNETS`].
    pub subnets: Vec<Subnet>,
    /// Whether its `operstate` says it is up.
    pub up: bool,
}

/// A process's connections whose remote address lies in one bridge's subnet.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BridgedCount {
    /// The bridge's interface index.
    pub bridge: u32,
    /// The connections.
    pub count: u32,
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use super::*;

    fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(a, b, c, d))
    }

    #[test]
    fn should_label_an_endpoint_with_its_protocol_address_and_port_only() {
        let key = |role, addr| EndpointKey {
            role,
            transport: Transport::Tcp,
            addr,
            port: 443,
        };
        assert_eq!(
            key(Role::Service, v4(203, 0, 113, 7)).label(),
            "tcp 203.0.113.7:443"
        );
        let v6 = IpAddr::V6("2001:db8::1".parse::<Ipv6Addr>().unwrap());
        assert_eq!(key(Role::Service, v6).label(), "tcp [2001:db8::1]:443");
        let client = EndpointKey {
            port: 22,
            ..key(Role::Client, v4(198, 51, 100, 20))
        };
        assert_eq!(client.label(), "client 198.51.100.20 -> tcp/22");
    }

    #[test]
    fn should_test_an_address_against_a_subnet_by_its_prefix() {
        let net = Subnet {
            addr: v4(172, 17, 0, 0),
            prefix: 16,
        };
        assert!(net.contains(v4(172, 17, 3, 9)));
        assert!(!net.contains(v4(172, 18, 0, 1)));
        let all = Subnet {
            addr: v4(0, 0, 0, 0),
            prefix: 0,
        };
        assert!(all.contains(v4(8, 8, 8, 8)), "a default route holds all");
        let host = Subnet {
            addr: v4(10, 0, 0, 1),
            prefix: 40,
        };
        assert!(host.contains(v4(10, 0, 0, 1)) && !host.contains(v4(10, 0, 0, 2)));
        let v6 = Subnet {
            addr: IpAddr::V6("fd00:1::".parse().unwrap()),
            prefix: 64,
        };
        assert!(v6.contains(IpAddr::V6("fd00:1::5".parse().unwrap())));
        assert!(!v6.contains(IpAddr::V6("fd00:2::5".parse().unwrap())));
        assert!(!v6.contains(v4(10, 0, 0, 1)), "another family never");
    }

    /// Every field that travels, named (ADR-202 decision 6). A new field fails to compile
    /// here until someone has checked it carries no host name, path or inode, and added it.
    #[test]
    fn should_send_only_the_reviewed_fields() {
        let EndpointCount { id: _, count: _ } = EndpointCount { id: 0, count: 0 };
        let BridgedCount {
            bridge: _,
            count: _,
        } = BridgedCount {
            bridge: 0,
            count: 0,
        };
        let Endpoint {
            id: _,
            key:
                EndpointKey {
                    role: _,
                    transport: _,
                    addr: _,
                    port: _,
                },
        } = Endpoint {
            id: 0,
            key: EndpointKey {
                role: Role::Service,
                transport: Transport::Tcp,
                addr: v4(127, 0, 0, 1),
                port: 1,
            },
        };
        let Bridge {
            index: _,
            name: _,
            subnets: _,
            up: _,
        } = Bridge {
            index: 0,
            name: String::new(),
            subnets: Vec::new(),
            up: false,
        };
        let Subnet { addr: _, prefix: _ } = Subnet {
            addr: v4(10, 0, 0, 0),
            prefix: 8,
        };
    }

    #[test]
    fn should_bound_the_encoded_size_of_an_endpoint() {
        let widest = Endpoint {
            id: u32::MAX,
            key: EndpointKey {
                role: Role::Client,
                transport: Transport::Udp,
                addr: IpAddr::V6(Ipv6Addr::from(u128::MAX)),
                port: u16::MAX,
            },
        };
        let len = postcard::to_allocvec(&widest).unwrap().len();
        assert!(len <= MAX_ENDPOINT_BYTES, "{len}");
        let v4 = Endpoint {
            id: 7,
            key: EndpointKey {
                addr: v4(203, 0, 113, 7),
                port: 443,
                ..widest.key
            },
        };
        let len = postcard::to_allocvec(&v4).unwrap().len();
        assert!(
            len <= 12,
            "about 12 bytes for IPv4 (ADR-202 decision 6): {len}"
        );
    }
}
