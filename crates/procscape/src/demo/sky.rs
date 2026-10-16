//! The demo's synthetic endpoint table and bridges (ADR-202), so `--demo` shows clouds, fans
//! and both kinds of endpoint without a collector. Every address is from the ranges kept for
//! documentation (RFC 5737's 192.0.2.0/24, 198.51.100.0/24 and 203.0.113.0/24, RFC 3849's
//! `2001:db8::/32`), so no real host is named.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use procscape_layout::Node;
use procscape_protocol::{
    Bridge, BridgedCount, Endpoint, EndpointCount, EndpointKey, Ends, ProcessId, Role, Subnet,
    Transport,
};

use crate::sky::SkyTable;

fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(a, b, c, d))
}

fn v6(last: u16) -> IpAddr {
    IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0x4, 0, 0, 0, 0, last))
}

/// The table's endpoints, by id, and which demo process reaches each, how often.
struct Plan {
    endpoints: Vec<Endpoint>,
    uses: Vec<(&'static str, u32, u32)>,
}

impl Plan {
    fn add(&mut self, role: Role, transport: Transport, addr: IpAddr, port: u16) -> u32 {
        let id = u32::try_from(self.endpoints.len()).unwrap_or(u32::MAX) + 1;
        self.endpoints.push(Endpoint {
            id,
            key: EndpointKey {
                role,
                transport,
                addr,
                port,
            },
        });
        id
    }

    fn uses(&mut self, process: &'static str, id: u32, count: u32) {
        self.uses.push((process, id, count));
    }
}

/// The endpoint table and bridges, and each demo process's endpoints and bridged counts
/// written into its ends: a browser and an editor sharing web servers in a few networks,
/// the editor's git over ssh, a resolver and DHCP for `NetworkManager`, two ssh clients of
/// the host's sshd, and an ephemeral peer; containerd's connections on docker0.
pub(crate) fn sky(nodes: &[Node], ends: &mut Vec<(ProcessId, Ends)>) -> SkyTable {
    use Role::{Client, Service};
    use Transport::{Tcp, Udp};
    let mut p = Plan {
        endpoints: Vec::new(),
        uses: Vec::new(),
    };
    // Web servers in four networks, two of them shared by chrome and code.
    let mut web = Vec::new();
    for (net, hosts) in [
        (
            (203, 0, 113),
            &[7, 9, 21, 22, 40, 41, 52, 60, 77, 80, 99][..],
        ),
        ((198, 51, 100), &[5, 6, 7][..]),
        ((192, 0, 2), &[44][..]),
    ] {
        for &h in hosts {
            web.push(p.add(Service, Tcp, v4(net.0, net.1, net.2, h), 443));
        }
    }
    web.push(p.add(Service, Tcp, v6(0x10), 443));
    web.push(p.add(Service, Udp, v6(0x11), 443));
    for (k, &id) in web.iter().enumerate() {
        let count = [6, 4, 3, 3, 2, 2, 2, 1, 1, 1, 1, 2, 1, 1, 1, 3, 2][k % 17];
        p.uses("chrome", id, count);
    }
    p.uses("code", web[0], 2);
    p.uses("code", web[12], 1);
    let plain = p.add(Service, Tcp, v4(203, 0, 113, 7), 80);
    p.uses("chrome", plain, 1);
    let git = p.add(Service, Tcp, v4(192, 0, 2, 30), 22);
    p.uses("code", git, 2);
    let stun = p.add(Service, Udp, v4(198, 51, 100, 200), 3478);
    p.uses("chrome", stun, 1);
    let peer = p.add(Service, Udp, v4(203, 0, 113, 150), 41_641);
    p.uses("code", peer, 1);
    let dns = p.add(Service, Udp, v4(192, 0, 2, 53), 53);
    p.uses("NetworkManager", dns, 2);
    let dhcp = p.add(Service, Udp, v4(192, 0, 2, 1), 67);
    p.uses("NetworkManager", dhcp, 1);
    // Two clients of the host's ssh port, served by sshd's sessions.
    let a = p.add(Client, Tcp, v4(198, 51, 100, 20), 22);
    let b = p.add(Client, Tcp, v6(0x22), 22);
    p.uses("sshd", a, 1);
    p.uses("sshd", b, 1);

    let first = |name: &str| nodes.iter().find(|n| n.name == name).map(|n| n.id);
    for (name, id, count) in p.uses {
        let Some(pid) = first(name) else { continue };
        let at = if let Some(i) = ends.iter().position(|(p, _)| *p == pid) {
            i
        } else {
            ends.push((pid, Ends::default()));
            ends.len() - 1
        };
        ends[at].1.endpoints.push(EndpointCount { id, count });
    }
    let docker0 = 4;
    if let Some(pid) = first("containerd")
        && let Some((_, e)) = ends.iter_mut().find(|(p, _)| *p == pid)
    {
        e.bridged.push(BridgedCount {
            bridge: docker0,
            count: 3,
        });
    }
    for (_, e) in ends.iter_mut() {
        e.endpoints
            .sort_unstable_by(|a, b| b.count.cmp(&a.count).then(a.id.cmp(&b.id)));
        // The beam's count is the connections to its endpoints.
        if !e.endpoints.is_empty() {
            e.off_host = e.endpoints.iter().map(|c| c.count).sum::<u32>() + e.endpoints_left;
        }
    }
    ends.sort_unstable_by_key(|(id, _)| *id);
    SkyTable::new(
        p.endpoints,
        vec![Bridge {
            index: docker0,
            name: "docker0".into(),
            subnets: vec![Subnet {
                addr: v4(172, 17, 0, 0),
                prefix: 16,
            }],
            up: true,
        }],
    )
}
