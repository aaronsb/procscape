//! A synthetic machine of about 1,040 processes (the reference count) for previews without a
//! collector: `kthreadd` with its kernel workers, and `systemd` with services, a desktop
//! session, a browser and a few shells. It is laid out and fed like live data.

use std::sync::mpsc::Sender;

use procscape_layout::{Node, Placement};
use procscape_protocol::ProcessId;

use crate::{
    category,
    towers::{FOOTPRINT, FeedEvent, TowerSpec},
};

/// Deterministic hash for demo content (the `SplitMix64` finalizer).
fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Uniform value in `[0, 1)` from a hash.
fn unit(h: u64) -> f32 {
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// Builds the process tree.
struct Machine {
    nodes: Vec<Node>,
}

impl Machine {
    fn add(&mut self, parent: Option<u32>, name: &str) -> u32 {
        let pid = u32::try_from(self.nodes.len() + 1).unwrap_or(u32::MAX);
        let id = |pid: u32| ProcessId {
            pid,
            start_ticks: u64::from(pid),
        };
        self.nodes.push(Node {
            id: id(pid),
            parent: parent.map(id),
            name: name.to_owned(),
            category: category::of(name),
            family: category::family(name),
            peers: 0,
        });
        pid
    }

    fn many(&mut self, parent: u32, name: &str, count: u32) {
        for i in 0..count {
            self.add(Some(parent), &format!("{name}/{i}"));
        }
    }
}

fn machine() -> Vec<Node> {
    let mut m = Machine { nodes: Vec::new() };
    let init = m.add(None, "systemd");
    let kthreadd = m.add(None, "kthreadd");
    for (name, count) in [
        ("kworker", 480),
        ("ksoftirqd", 32),
        ("migration", 32),
        ("cpuhp", 32),
        ("idle_inject", 32),
        ("irq", 90),
        ("kblockd", 4),
        ("btrfs-worker", 40),
        ("nvme-wq", 8),
        ("kswapd", 2),
        ("kcompactd", 2),
        ("amdgpu-ring", 24),
    ] {
        m.many(kthreadd, name, count);
    }
    for service in [
        "systemd-journald",
        "systemd-udevd",
        "dbus-broker",
        "NetworkManager",
        "polkitd",
        "udisksd",
        "upowerd",
        "bluetoothd",
        "avahi-daemon",
        "sshd",
        "cron",
        "containerd",
    ] {
        m.add(Some(init), service);
    }
    let sddm = m.add(Some(init), "sddm");
    let user = m.add(Some(init), "systemd");
    let kwin = m.add(Some(sddm), "kwin_wayland");
    m.add(Some(kwin), "Xwayland");
    for service in [
        "pipewire",
        "wireplumber",
        "dbus-broker",
        "kwalletd6",
        "baloo_file",
        "xdg-desktop-portal",
    ] {
        m.add(Some(user), service);
    }
    let shell = m.add(Some(user), "plasmashell");
    let chrome = m.add(Some(shell), "chrome");
    m.many(chrome, "chrome", 100);
    let zygote = m.add(Some(chrome), "chrome-zygote");
    m.many(zygote, "chrome", 40);
    for _ in 0..6 {
        let konsole = m.add(Some(shell), "konsole");
        let zsh = m.add(Some(konsole), "zsh");
        let tool = m.add(Some(zsh), "node");
        m.many(tool, "node", 4);
        m.add(Some(zsh), "cargo");
    }
    let code = m.add(Some(shell), "code");
    m.many(code, "code", 46);
    m.nodes
}

/// Sends one reset holding the whole demo machine.
pub fn feed(tx: &Sender<FeedEvent>) {
    let nodes = machine();
    let placement = Placement::full(&nodes);
    let towers = nodes
        .iter()
        .filter_map(|n| {
            let h = hash(u64::from(n.id.pid));
            Some(TowerSpec {
                id: n.id,
                category: n.category,
                // Most towers modest, a few tall.
                height: 1.0 + 15.0 * unit(hash(h)).powi(3),
                width: FOOTPRINT * (0.7 + 0.8 * unit(hash(h ^ 1))),
                at: placement.spot(n.id)?,
            })
        })
        .collect();
    let _ = tx.send(FeedEvent::Reset(towers));
}
