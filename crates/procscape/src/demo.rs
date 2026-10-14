//! A synthetic machine of about 1,040 processes (the reference count) for previews without a
//! collector: `kthreadd` with its kernel workers, and `systemd` with services, a desktop
//! session, a browser and a few shells. Each user process gets a synthetic memory map shaped
//! like a real one. It is laid out and fed like live data.

use std::sync::mpsc::Sender;

use procscape_layout::{Node, Placement};
use procscape_protocol::{PathId, Perms, ProcessId, Region};

use crate::{
    cards::{self, Card},
    category, palette,
    slots::Layout,
    towers::{FeedEvent, TowerSpec},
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

/// Paths the synthetic maps refer to; entry `i` is path id `i + 1`.
const PATHS: [&str; 12] = [
    "/usr/bin/demo",
    "[heap]",
    "[stack]",
    "[vvar]",
    "[vdso]",
    "/usr/lib/libc.so.6",
    "/usr/lib/libm.so.6",
    "/usr/lib/libstdc++.so.6",
    "/usr/lib/libssl.so.3",
    "/usr/lib/libQt6Core.so.6",
    "/usr/lib/libgtk-4.so.1",
    "/usr/lib/locale/locale-archive",
];
const EXE: u32 = 1;
const HEAP: u32 = 2;
const STACK: u32 = 3;
const VVAR: u32 = 4;
const VDSO: u32 = 5;
const FIRST_LIBRARY: u32 = 6;
/// Libraries in [`PATHS`], from [`FIRST_LIBRARY`].
const LIBRARIES: u32 = 6;
const LOCALE: u32 = 12;

fn path(id: PathId) -> &'static str {
    id.0.checked_sub(1).map_or("", |i| PATHS[i as usize])
}

/// Builds a map region by region at rising addresses.
struct MapBuilder {
    regions: Vec<Region>,
    next: u64,
    seed: u64,
}

impl MapBuilder {
    fn region(&mut self, len: u64, perms: u8, inode: u64, path: u32) {
        let len = len.max(4096) & !4095;
        self.regions.push(Region {
            start: self.next,
            end: self.next + len,
            perms: Perms(perms),
            offset: 0,
            dev: if inode == 0 { 0 } else { 0x803 },
            inode,
            path: PathId(path),
        });
        self.next += len;
    }

    /// A size spread evenly in log between `lo` and `hi`.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn size(&mut self, lo: u64, hi: u64) -> u64 {
        self.seed = hash(self.seed);
        let (lo, hi) = ((lo as f64).ln(), (hi as f64).ln());
        (lo + (hi - lo) * f64::from(unit(self.seed))).exp() as u64
    }

    /// A file mapped the way the loader maps a library: read-only, code, a guard,
    /// read-only, writable.
    fn file(&mut self, inode: u64, path: u32, scale: u64) {
        const R: u8 = Perms::READ;
        let layout = [
            (self.size(4 << 10, 256 << 10), R),
            (self.size(16 << 10, scale << 20), R | Perms::EXEC),
            (self.size(4 << 10, 2 << 20), 0),
            (self.size(4 << 10, 1 << 20), R),
            (self.size(4 << 10, 64 << 10), R | Perms::WRITE),
        ];
        for (len, perms) in layout {
            self.region(len, perms, inode, path);
        }
    }
}

/// A synthetic memory map; `weight` scales how much a process maps (1 for a daemon, more
/// for a browser or an editor).
fn map(pid: u32, weight: u64) -> Vec<Region> {
    const RW: u8 = Perms::READ | Perms::WRITE;
    let mut m = MapBuilder {
        regions: Vec::new(),
        next: 0x5555_0000_0000,
        seed: hash(u64::from(pid)),
    };
    m.file(1, EXE, 2 * weight);
    let heap = m.size(132 << 10, weight << 24);
    m.region(heap, RW, 0, HEAP);
    m.next = 0x7f00_0000_0000;
    for _ in 0..m.size(2, 8 * weight) {
        let len = m.size(4 << 10, weight << 26);
        m.region(len, RW, 0, 0);
    }
    // Thread stacks, each under its guard page.
    for _ in 0..m.size(1, 4 * weight) {
        m.region(4096, 0, 0, 0);
        m.region(8 << 20, RW, 0, 0);
    }
    if weight > 4 {
        // A runtime's address-space cage.
        m.region(16 << 30, 0, 0, 0);
    }
    let libraries = u32::try_from(m.size(4, 6 * weight)).map_or(LIBRARIES, |n| n.min(LIBRARIES));
    for i in 0..libraries {
        m.file(100 + u64::from(i), FIRST_LIBRARY + i, weight.min(8));
    }
    let locale = m.size(1 << 20, 4 << 20);
    m.region(locale, Perms::READ, 99, LOCALE);
    m.region(132 << 10, RW, 0, STACK);
    m.region(16 << 10, Perms::READ, 0, VVAR);
    m.region(8 << 10, Perms::READ | Perms::EXEC, 0, VDSO);
    m.regions
}

/// How much a demo process maps, by name.
fn weight(name: &str) -> u64 {
    match name.split('/').next().unwrap_or(name) {
        "chrome" | "code" => 6,
        "plasmashell" | "kwin_wayland" | "Xwayland" => 8,
        "node" | "cargo" => 3,
        _ => 1,
    }
}

/// Sends one reset holding the whole demo machine.
pub fn feed(tx: &Sender<FeedEvent>) {
    let nodes = machine();
    let placement = Placement::full(&nodes);
    let kthreadd = nodes.iter().find(|n| n.name == "kthreadd").map(|n| n.id);
    let cards: Vec<Vec<Card>> = nodes
        .iter()
        .map(|n| {
            let kernel = Some(n.id) == kthreadd || n.parent == kthreadd;
            if kernel {
                Vec::new()
            } else {
                cards::cards(&map(n.id.pid, weight(&n.name)), path)
            }
        })
        .collect();
    let towers: Vec<&[Card]> = cards.iter().map(Vec::as_slice).collect();
    // The demo always maps some processes, so it always has a reference.
    let reference = cards::calibrate(&towers).unwrap_or(1.0);
    let families = procscape_layout::families(&nodes);
    let shades = palette::family_shades(&families);
    let towers = nodes
        .iter()
        .zip(cards)
        .filter_map(|(n, cards)| {
            let (_, stacked) = Layout::new(cards, reference);
            Some(TowerSpec {
                id: n.id,
                name: n.name.clone(),
                category: n.category,
                cards: stacked.cards,
                stack: stacked.stack,
                at: placement.spot(n.id)?,
                shade: shades.get(&n.id).copied().unwrap_or(0.0),
            })
        })
        .collect();
    let _ = tx.send(FeedEvent::Reset(towers));
    let _ = tx.send(FeedEvent::Floors(placement.upper_floors()));
    let _ = tx.send(FeedEvent::Families(families));
}
