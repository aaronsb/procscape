//! What lies at rest below the machine, and how many files each process holds open on it
//! (ADR-203).
//!
//! - **Block devices** from `/sys/block` ([`blocks`]), read at the first scan and again in
//!   any scan where `/proc/partitions` differs from the copy last read.
//! - **Filesystems**, one per superblock, from the collector's own `/proc/self/mountinfo`
//!   ([`mountinfo`]), held open and polled each scan with no wait. A reported change sets a
//!   pending flag, which only a re-read clears; a re-read waits until the lesser of 100
//!   times the last one's cost and [`MAX_REREAD_WAIT`] has passed. Usage is measured each
//!   scan for local and memory filesystems only, by [`walk`], on a thread of its own with a
//!   deadline ([`usage`]), and never while a change to the table is pending. A filesystem
//!   on a loop or network block device, or on a holder built from one, is not measured:
//!   a user can serve its I/O.
//! - **Swap areas** from `/proc/swaps` each scan, and each disk's I/O totals from
//!   `/proc/diskstats` each tick ([`stats`]).
//! - **File links**: each process's regular files, counted by the descriptor scan by mount
//!   id, placed on the filesystem their mount belongs to. A file whose mount the
//!   collector's table does not hold counts as elsewhere: a memfd, or a file opened through
//!   another mount namespace, whose own table this slice does not read yet (GH #105).
//!
//! Storage objects go out in every mode, since every local user can read them; file counts
//! follow the descriptors the scan could read, the user's own unprivileged and under
//! `--conceal`, everyone's privileged.

pub mod blocks;
pub mod mountinfo;
pub mod stats;
pub mod usage;
pub mod walk;

use std::{
    collections::{HashMap, HashSet},
    fmt,
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use procscape_protocol::{
    DiskIo, FileLinks, Filesystem, FsKind, Fuse, MAX_MOUNTS, ProcessFiles, ProcessId, Storage,
    StorageChange, SwapArea, SwapKind,
};

use self::{
    blocks::{Blocks, bounded},
    mountinfo::{Mount, MountTable, is_under},
    stats::{MAX_DISKSTATS_FILE, MAX_SWAPS_FILE},
    usage::{Held, Target, Usages, WALK_TRIES, Watch},
    walk::Reach,
};

/// Most filesystems sent.
pub const MAX_FILESYSTEMS: usize = 1024;
/// Longest mount point kept; a longer one is cut and its filesystem marked so.
pub const MAX_MOUNT_POINT: usize = 4096;
/// Longest network source kept.
pub const MAX_SOURCE: usize = 1024;
/// Longest FUSE subtype kept.
pub const MAX_SUBTYPE: usize = 64;
/// Mount point and source text all filesystems of one state share; past it a filesystem
/// carries only the count of its mount points.
pub const MAX_TEXT: usize = 1 << 20;
/// The longest a re-read of the mount table waits after the last.
pub const MAX_REREAD_WAIT: Duration = Duration::from_secs(30);
/// A re-read waits this many times what the last one cost.
pub const REREAD_SPACING: u32 = 100;
/// Why a filesystem on a device a user can serve is not measured.
const USER_SERVED: &str = "on a loop or network block device, whose I/O a user may serve";

/// Whose usage the walk may measure (ADR-203 decision 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsagePolicy {
    /// Every local and memory filesystem the walk reaches: unprivileged, the kernel refuses
    /// what the user cannot reach; privileged, everything is reached by default.
    Any,
    /// Under `--conceal` with privilege: only what this user could reach.
    Reachable(Reach),
    /// Under `--conceal` with privilege, when the user cannot be found: none.
    Withheld,
}

impl UsagePolicy {
    /// The policy for a run: under `--conceal` with privilege, the invoking user's reach.
    #[must_use]
    pub fn for_run(conceal: bool, privileged: bool) -> Self {
        if !(conceal && privileged) {
            return Self::Any;
        }
        crate::launch::invoking_user().map_or(Self::Withheld, |user| {
            Self::Reachable(Reach { uid: user.uid })
        })
    }
}

/// How long the storage reads of the last tick took, and what they found, for `--dump`.
#[derive(Clone, Debug, Default)]
pub struct StorageReport {
    /// `/sys/block`, µs, on a scan that read it.
    pub blocks_us: Option<f64>,
    /// The `/proc/partitions` check, µs.
    pub partitions_us: f64,
    /// The mount table's poll, µs.
    pub poll_us: f64,
    /// The mount table, µs, on a scan that read it.
    pub mounts_us: Option<f64>,
    /// A change is waiting for the rate limit.
    pub pending: bool,
    /// The usage walk, µs: the scan's wait for it.
    pub walk_us: f64,
    /// Why no walk ran this scan, if none did.
    pub walk_held: Option<Held>,
    /// Filesystems whose walk overran and that are not walked until their mounts change.
    pub stuck: usize,
    /// Filesystems measured.
    pub measured: usize,
    /// Filesystems refused, by device, with why.
    pub refused: Vec<(u32, &'static str)>,
    /// `/proc/swaps`, µs.
    pub swaps_us: f64,
    /// `/proc/diskstats`, µs.
    pub diskstats_us: f64,
    /// Counting file links, µs.
    pub files_us: f64,
}

fn us(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e6
}

impl fmt::Display for StorageReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let opt =
            |v: Option<f64>| v.map_or_else(|| "not read".to_owned(), |v| format!("{v:.0} µs"));
        write!(
            f,
            "  storage reads: /sys/block {} · /proc/partitions {:.0} µs · mountinfo poll {:.1} µs, read {}{} · usage walk {:.0} µs{} ({} measured, {} refused, {} stuck) · /proc/swaps {:.0} µs · /proc/diskstats {:.0} µs · file links {:.0} µs",
            opt(self.blocks_us),
            self.partitions_us,
            self.poll_us,
            opt(self.mounts_us),
            if self.pending {
                " (change pending)"
            } else {
                ""
            },
            self.walk_us,
            self.walk_held
                .map_or_else(String::new, |h| format!(" {}", h.label())),
            self.measured,
            self.refused.len(),
            self.stuck,
            self.swaps_us,
            self.diskstats_us,
            self.files_us,
        )
    }
}

/// The collector's view of storage, and what it last sent.
pub struct StorageState {
    /// `/sys/block`, or a fake one in tests.
    sys_block: PathBuf,
    blocks: Option<Blocks>,
    partitions: Option<Vec<u8>>,
    /// `/proc/self/mountinfo`, held open to be polled.
    watch: Option<Watch>,
    table: Arc<MountTable>,
    /// How many changes the held table had reported when the table was last read.
    read_at: u64,
    /// The table must be read again: never read, or a change was reported.
    pending: bool,
    /// When the next re-read may run.
    next_read: Option<Instant>,
    own_uid: u32,
    policy: UsagePolicy,
    /// The walk thread and what it last measured.
    usages: Usages,
    /// Storage as last sent.
    sent: Storage,
    /// Each process's file links as last sent, the empty ones left out.
    files: HashMap<ProcessId, FileLinks>,
    /// What the last tick read.
    pub report: StorageReport,
}

impl StorageState {
    /// A state that reads nothing until its first scan.
    #[must_use]
    pub fn new(own_uid: u32, policy: UsagePolicy) -> Self {
        Self {
            sys_block: PathBuf::from("/sys/block"),
            blocks: None,
            partitions: None,
            watch: None,
            table: Arc::new(MountTable::default()),
            read_at: 0,
            pending: true,
            next_read: None,
            own_uid,
            policy,
            usages: Usages::new(),
            sent: Storage::default(),
            files: HashMap::new(),
            report: StorageReport::default(),
        }
    }

    /// The collector's mount table as last read.
    #[must_use]
    pub fn table(&self) -> &MountTable {
        &self.table
    }

    /// Storage and file links as last sent, for a snapshot.
    #[must_use]
    pub fn snapshot(&self) -> (Storage, ProcessFiles) {
        let mut files: ProcessFiles = self
            .files
            .iter()
            .map(|(id, links)| (*id, links.clone()))
            .collect();
        files.sort_unstable_by_key(|(id, _)| *id);
        (self.sent.clone(), files)
    }

    /// Reads this tick's storage and returns how it changed: on a `scanning` tick
    /// everything, otherwise each disk's I/O totals alone.
    pub fn tick(&mut self, scanning: bool) -> StorageChange {
        self.report = StorageReport::default();
        let mut next = if scanning {
            self.scan()
        } else {
            Storage {
                io: Vec::new(),
                ..self.sent.clone()
            }
        };
        let t = Instant::now();
        next.io = self.diskstats();
        self.report.diskstats_us = us(t);
        let change = StorageChange::between(&self.sent, &next);
        self.sent = next;
        change
    }

    /// The devices, filesystems and swap areas as they stand now.
    fn scan(&mut self) -> Storage {
        let t = Instant::now();
        let partitions = blocks::partitions_text();
        self.report.partitions_us = us(t);
        if self.blocks.is_none() || partitions != self.partitions {
            let t = Instant::now();
            self.blocks = Some(Blocks::read(&self.sys_block));
            self.report.blocks_us = Some(us(t));
            self.partitions = partitions;
        }
        self.poll_mounts();
        let blocks = self.blocks.clone().unwrap_or_default();
        let t = Instant::now();
        let filesystems = self.filesystems(&blocks);
        self.report.walk_us = us(t);
        let t = Instant::now();
        let swaps = self.swaps(&blocks, &filesystems);
        self.report.swaps_us = us(t);
        Storage {
            devices: blocks.devices,
            filesystems,
            swaps,
            io: Vec::new(),
        }
    }

    /// Polls the held mount table and reads it again when a change waits and the rate
    /// limit allows.
    fn poll_mounts(&mut self) {
        let t = Instant::now();
        if self.watch.is_none() {
            self.watch = Watch::open();
            self.pending = true;
        }
        if let Some(watch) = &self.watch
            && watch.poll() != self.read_at
        {
            self.pending = true;
        }
        self.report.poll_us = us(t);
        let now = Instant::now();
        if !self.pending || self.next_read.is_some_and(|at| now < at) {
            self.report.pending = self.pending;
            return;
        }
        let Some(watch) = &self.watch else {
            return;
        };
        // The count before reading: a change made during the read leaves it pending.
        let at = watch.poll();
        let t = Instant::now();
        let mut file = watch.file();
        let read = file
            .seek(SeekFrom::Start(0))
            .and_then(|_| MountTable::read(BufReader::new(file), self.own_uid));
        let cost = t.elapsed();
        self.report.mounts_us = Some(us(t));
        self.next_read = Some(now + spacing(cost));
        if let Ok(table) = read {
            self.table = Arc::new(table);
            self.read_at = at;
            self.pending = false;
        }
    }

    /// Every filesystem from the table, one per superblock, in the order the bounds fill
    /// them: every kind but FUSE, then the user's own FUSE mounts, then other users'. Each
    /// local and memory filesystem carries its usage as the walk thread last measured it.
    fn filesystems(&mut self, blocks: &Blocks) -> Vec<Filesystem> {
        let table = Arc::clone(&self.table);
        let mut groups: Vec<(u32, Vec<&Mount>)> = Vec::new();
        let mut at: HashMap<u32, usize> = HashMap::new();
        for mount in table.mounts.iter().filter(|m| m.kind.is_some()) {
            let i = *at.entry(mount.dev).or_insert_with(|| {
                groups.push((mount.dev, Vec::new()));
                groups.len() - 1
            });
            groups[i].1.push(mount);
        }
        let own = self.own_uid;
        let rank = |mounts: &[&Mount]| match mounts[0].kind {
            Some(FsKind::Fuse) if mounts[0].user_id == Some(own) => 1,
            Some(FsKind::Fuse) => 2,
            _ => 0,
        };
        groups.sort_by_key(|(_, mounts)| rank(mounts));
        groups.truncate(MAX_FILESYSTEMS);
        let mut text_left = MAX_TEXT;
        let described: Vec<Filesystem> = groups
            .iter()
            .map(|(dev, mounts)| describe(*dev, mounts, blocks, &table, &mut text_left))
            .collect();
        let walked = |f: &Filesystem| {
            f.kind.measured() && !f.on.is_some_and(|on| blocks.served_by_a_user(on))
        };
        let reach = match self.policy {
            UsagePolicy::Any => Some(None),
            UsagePolicy::Reachable(reach) => Some(Some(reach)),
            UsagePolicy::Withheld => None,
        };
        let t = Instant::now();
        if let Some(reach) = reach {
            let targets = groups
                .iter()
                .zip(&described)
                .filter(|(_, f)| walked(f))
                .map(|((dev, mounts), _)| Target {
                    dev: *dev,
                    mounts: mounts.iter().take(WALK_TRIES).map(|&m| m.clone()).collect(),
                })
                .collect();
            let watch = (self.watch.as_ref(), self.read_at, self.pending);
            self.report.walk_held = self.usages.measure(&table, targets, reach, watch);
            self.report.stuck = self.usages.stuck();
        }
        self.report.walk_us = us(t);
        let mut refused = Vec::new();
        let mut measured = 0;
        let out = described
            .into_iter()
            .map(|mut fs| {
                if !fs.kind.measured() {
                    return fs;
                }
                let result = if reach.is_none() {
                    Some(Err("withheld under --conceal: no user to judge by"))
                } else if walked(&fs) {
                    self.usages.usage(fs.dev)
                } else {
                    Some(Err(USER_SERVED))
                };
                match result {
                    Some(Ok(usage)) => {
                        measured += 1;
                        fs.usage = Some(usage);
                    }
                    Some(Err(why)) => refused.push((fs.dev, why)),
                    None => {}
                }
                fs
            })
            .collect();
        self.report.measured = measured;
        self.report.refused = refused;
        out
    }

    /// Swap areas, each on its device or partition, or a swap file on the filesystem
    /// whose mount point is the longest prefix of its path.
    fn swaps(&self, blocks: &Blocks, filesystems: &[Filesystem]) -> Vec<SwapArea> {
        let mut text = Vec::new();
        let read = File::open("/proc/swaps")
            .and_then(|f| f.take(MAX_SWAPS_FILE as u64).read_to_end(&mut text));
        if read.is_err() {
            return Vec::new();
        }
        let sent: HashSet<u32> = filesystems.iter().map(|f| f.dev).collect();
        stats::parse_swaps(stats::whole_rows(&text, MAX_SWAPS_FILE))
            .iter()
            .map(|row| {
                let on = match row.kind {
                    SwapKind::Partition => row
                        .path
                        .rsplit(|&b| b == b'/')
                        .next()
                        .and_then(|name| blocks.named(name)),
                    SwapKind::File => holder(&self.table, &row.path, &sent),
                };
                row.area(on)
            })
            .collect()
    }

    /// Each whole device's I/O totals.
    fn diskstats(&self) -> Vec<DiskIo> {
        let Some(blocks) = &self.blocks else {
            return Vec::new();
        };
        let mut text = Vec::new();
        let read = File::open("/proc/diskstats")
            .and_then(|f| f.take(MAX_DISKSTATS_FILE as u64).read_to_end(&mut text));
        if read.is_err() {
            return Vec::new();
        }
        let whole: HashSet<u32> = blocks.devices.iter().map(|d| d.dev).collect();
        stats::parse_diskstats(stats::whole_rows(&text, MAX_DISKSTATS_FILE), |dev| {
            whole.contains(&dev)
        })
    }

    /// Counts each process's regular files per filesystem and returns the counts that
    /// changed. `processes` gives each live process, the mount ids of its regular files as
    /// the last scan read them, and whether its counts may go out. Off a `scanning` tick
    /// only counts that may no longer go out are cleared.
    pub fn files<'a>(
        &mut self,
        processes: impl Iterator<Item = (ProcessId, Option<FileCounts<'a>>, bool)>,
        scanning: bool,
    ) -> ProcessFiles {
        let t = Instant::now();
        // Mount id to filesystem, for the filesystems sent; needed only on a scan tick.
        let by_mount: HashMap<u64, u32> = if scanning {
            let sent: HashSet<u32> = self.sent.filesystems.iter().map(|f| f.dev).collect();
            self.table
                .mounts
                .iter()
                .filter(|m| sent.contains(&m.dev))
                .map(|m| (m.id, m.dev))
                .collect()
        } else {
            HashMap::new()
        };
        let mut changed = Vec::new();
        let mut alive = HashSet::new();
        for (id, counts, visible) in processes {
            alive.insert(id);
            let links = match (visible, counts) {
                (true, Some(_)) if !scanning => continue,
                (true, Some(counts)) => place(counts, &by_mount),
                _ => FileLinks::default(),
            };
            let unchanged = self
                .files
                .get(&id)
                .map_or(links.is_empty(), |was| *was == links);
            if unchanged {
                continue;
            }
            changed.push((id, links.clone()));
            if links.is_empty() {
                self.files.remove(&id);
            } else {
                self.files.insert(id, links);
            }
        }
        self.files.retain(|id, _| alive.contains(id));
        changed.sort_unstable_by_key(|(id, _)| *id);
        self.report.files_us = us(t);
        changed
    }
}

/// How long after a re-read of the mount table that cost `cost` the next may run: a
/// spacing, not a queue, since the next re-read takes every change made meanwhile.
fn spacing(cost: Duration) -> Duration {
    (cost * REREAD_SPACING).min(MAX_REREAD_WAIT)
}

/// One process's regular files by mount id, and those with no mount id.
#[derive(Clone, Copy, Debug)]
pub struct FileCounts<'a> {
    /// Counts by mount id.
    pub by_mount: &'a [(u64, u32)],
    /// Files whose mount the kernel did not give.
    pub unplaced: u32,
}

/// A process's file links: each count on the filesystem its mount belongs to, the rest
/// elsewhere.
fn place(counts: FileCounts<'_>, by_mount: &HashMap<u64, u32>) -> FileLinks {
    let mut per_fs: HashMap<u32, u32> = HashMap::new();
    let mut elsewhere = counts.unplaced;
    for &(mount, n) in counts.by_mount {
        match by_mount.get(&mount) {
            Some(&dev) => {
                let c = per_fs.entry(dev).or_default();
                *c = c.saturating_add(n);
            }
            None => elsewhere = elsewhere.saturating_add(n),
        }
    }
    FileLinks::from_counts(per_fs, elsewhere)
}

/// The filesystem sent whose mount point is the longest prefix of `path`, by text.
fn holder(table: &MountTable, path: &[u8], sent: &HashSet<u32>) -> Option<u32> {
    table
        .mounts
        .iter()
        .filter(|m| sent.contains(&m.dev) && is_under(path, &m.point))
        .max_by_key(|m| m.point.len())
        .map(|m| m.dev)
}

/// Text decoded as sent: invalid UTF-8 replaced, cut at `max`.
fn text(bytes: &[u8], max: usize, cut: &mut bool) -> String {
    let (s, was_cut) = bounded(&String::from_utf8_lossy(bytes), max);
    *cut |= was_cut;
    s
}

/// What a filesystem stands on, by text alone (ADR-203 decision 2): a local filesystem
/// with a block device of its own is that device; otherwise its source's last component
/// names a device or partition, and `/dev/mapper/NAME` a device-mapper device; an overlay
/// lies on the filesystem whose mount point is the longest prefix of its upper layer.
fn stands_on(first: &Mount, blocks: &Blocks, table: &MountTable) -> Option<u32> {
    match first.kind? {
        FsKind::Local if first.major != 0 => Some(first.dev),
        FsKind::Local => first
            .source
            .strip_prefix(b"/dev/mapper/")
            .and_then(|name| blocks.mapped(name))
            .or_else(|| {
                let name = first.source.rsplit(|&b| b == b'/').next()?;
                blocks.named(name)
            }),
        FsKind::Overlay => {
            let upper = first.upperdir.as_deref()?;
            table
                .mounts
                .iter()
                .filter(|m| m.kind.is_some() && m.dev != first.dev && is_under(upper, &m.point))
                .max_by_key(|m| m.point.len())
                .map(|m| m.dev)
        }
        _ => None,
    }
}

/// One filesystem from its mounts, its text drawn from `text_left`.
fn describe(
    dev: u32,
    mounts: &[&Mount],
    blocks: &Blocks,
    table: &MountTable,
    text_left: &mut usize,
) -> Filesystem {
    let first = mounts[0];
    let kind = first.kind.unwrap_or(FsKind::Local);
    let mut cut = false;
    let mut shown = Vec::new();
    for m in mounts.iter().take(MAX_MOUNTS) {
        let point = text(&m.point, MAX_MOUNT_POINT, &mut cut);
        if point.len() > *text_left {
            break;
        }
        *text_left -= point.len();
        shown.push(point);
    }
    let source = (kind == FsKind::Network)
        .then(|| text(&first.source, MAX_SOURCE, &mut cut))
        .filter(|s| {
            let fits = s.len() <= *text_left;
            if fits {
                *text_left -= s.len();
            }
            fits
        });
    let fuse = (kind == FsKind::Fuse).then(|| Fuse {
        subtype: first
            .fstype
            .splitn(2, |&b| b == b'.')
            .nth(1)
            .map(|s| text(s, MAX_SUBTYPE, &mut cut))
            .unwrap_or_default(),
        owner: first.user_id,
    });
    Filesystem {
        dev,
        kind,
        fstype: text(&first.fstype, MAX_SUBTYPE + 8, &mut cut),
        more_mounts: u32::try_from(mounts.len() - shown.len()).unwrap_or(u32::MAX),
        mounts: shown,
        read_only: first.read_only,
        on: stands_on(first, blocks, table),
        source,
        fuse,
        usage: None,
        cut,
    }
}

#[cfg(test)]
mod tests;
