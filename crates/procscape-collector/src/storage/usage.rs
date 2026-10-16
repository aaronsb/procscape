//! Usage measured off the tick thread (ADR-203 decisions 3 and 10).
//!
//! `fstatfs` can wait on I/O: a vfat filesystem with no valid free count reads its FAT, a
//! udf one its space bitmap, and a filesystem on a loop device whose image a user serves
//! through FUSE, or on a failing USB stick, can hold that read as long as it likes, in an
//! uninterruptible wait. So the walks run on a thread of their own, one job at a time, and
//! the scan waits for them only until [`WALK_DEADLINE`]. It takes whatever results are in
//! and keeps each other filesystem's last usage. A filesystem whose walk is still running
//! at the deadline is marked stuck: it is sent with no usage, and not walked again until
//! its mounts change. While that walk has not returned no other is started, so at most one
//! walk is ever outstanding.
//!
//! The walks judge mounts by a table read earlier, and mount ids are reused. No job starts
//! while a change to the table is pending, and a job gives up as soon as the held
//! `mountinfo` reports a change ([`Watch`]); the filesystems it did not reach keep their
//! last usage.

use std::{
    collections::{HashMap, HashSet},
    fs::File,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use procscape_protocol::Usage;

use super::{
    mountinfo::{Mount, MountTable},
    walk::{self, Reach, Refusal},
};

/// How long a scan waits for its walks before it takes what is in.
pub const WALK_DEADLINE: Duration = Duration::from_millis(100);
/// Most mounts of one filesystem a walk tries before giving up on it.
pub const WALK_TRIES: usize = 4;

/// Why a stuck filesystem is sent with no usage.
pub const STUCK: Refusal =
    "its walk overran the deadline; not walked again until its mounts change";

/// The held `/proc/self/mountinfo` and how many changes it has reported. `poll` reports a
/// change once and clears it, so whichever of the scan and the walk sees it counts it here,
/// where the other finds it.
#[derive(Clone, Debug)]
pub struct Watch {
    file: Arc<File>,
    events: Arc<AtomicU64>,
}

impl Watch {
    /// Opens the collector's own mount table.
    #[must_use]
    pub fn open() -> Option<Self> {
        Some(Self {
            file: Arc::new(File::open("/proc/self/mountinfo").ok()?),
            events: Arc::new(AtomicU64::new(0)),
        })
    }

    /// The held file, to read the table from.
    #[must_use]
    pub fn file(&self) -> &File {
        &self.file
    }

    /// Polls the table with no wait and returns how many changes have been reported.
    pub fn poll(&self) -> u64 {
        let mut fds = [rustix::event::PollFd::new(
            &*self.file,
            rustix::event::PollFlags::PRI | rustix::event::PollFlags::ERR,
        )];
        let zero = rustix::event::Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        if rustix::event::poll(&mut fds, Some(&zero)).is_ok_and(|n| n > 0)
            && fds[0]
                .revents()
                .intersects(rustix::event::PollFlags::PRI | rustix::event::PollFlags::ERR)
        {
            self.events.fetch_add(1, Ordering::SeqCst);
        }
        self.events.load(Ordering::SeqCst)
    }

    /// Counts a change, as a poll that saw one does.
    #[cfg(test)]
    pub fn report_change(&self) {
        self.events.fetch_add(1, Ordering::SeqCst);
    }
}

/// One filesystem to measure: its device and the first of its mounts.
#[derive(Clone, Debug)]
pub struct Target {
    /// The filesystem's device.
    pub dev: u32,
    /// Its mounts, the first [`WALK_TRIES`] of which a walk tries in turn.
    pub mounts: Vec<Mount>,
}

/// How one filesystem is measured through one of its mounts: the table to judge by, the
/// mount, the user whose reach bounds it, and whether the table has changed since.
pub type Walk = dyn Fn(&MountTable, &Mount, Option<Reach>, &dyn Fn() -> bool) -> Result<Usage, Refusal>
    + Send
    + Sync;

/// A [`Walk`] the thread can hold.
pub type Walker = Arc<Walk>;

/// A batch of walks for the thread.
struct Job {
    id: u64,
    table: Arc<MountTable>,
    targets: Vec<Target>,
    reach: Option<Reach>,
    /// The change count the table was read at.
    read_at: u64,
}

/// What the thread reports of a job.
enum Report {
    /// It starts walking this filesystem.
    Start(u64, u32),
    /// This filesystem's result.
    Done(u64, u32, Result<Usage, Refusal>),
    /// The job is over, every target walked or the rest given up.
    End(u64),
}

/// Why no walk ran this scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// A change to the mount table waits to be read.
    Pending,
    /// An earlier walk has not returned.
    Busy,
    /// The walk thread could not be started.
    NoThread,
}

impl Held {
    /// A short reason for `--dump`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "held: a mount table change is pending",
            Self::Busy => "held: an earlier walk has not returned",
            Self::NoThread => "held: the walk thread could not start",
        }
    }
}

/// The walk thread, and what its walks last found.
pub struct Usages {
    walker: Walker,
    /// The thread's job sender and report receiver; the receiver behind a lock only so the
    /// state that holds it can be shared with the scan's threads, which never touch it.
    thread: Option<(Sender<Job>, Mutex<Receiver<Report>>)>,
    /// The job outstanding, and the filesystem it is walking with when it started.
    busy: Option<(u64, Option<(u32, Instant)>)>,
    next_job: u64,
    /// Each filesystem's last result.
    last: HashMap<u32, Result<Usage, Refusal>>,
    /// Filesystems whose walk overran, with their mounts then.
    stuck: HashMap<u32, Vec<(u64, Vec<u8>)>>,
}

impl Usages {
    /// Walks measured by [`walk::measure`].
    #[must_use]
    pub fn new() -> Self {
        Self::with_walker(Arc::new(walk::measure))
    }

    /// Walks measured by `walker`.
    #[must_use]
    pub fn with_walker(walker: Walker) -> Self {
        Self {
            walker,
            thread: None,
            busy: None,
            next_job: 0,
            last: HashMap::new(),
            stuck: HashMap::new(),
        }
    }

    /// Measures `targets` against `table`, read when `watch` had counted `read_at` changes;
    /// `pending` when a later change waits to be read. Waits at most [`WALK_DEADLINE`].
    /// Returns why no walk ran, if none did.
    pub fn measure(
        &mut self,
        table: &Arc<MountTable>,
        targets: Vec<Target>,
        reach: Option<Reach>,
        (watch, read_at, pending): (Option<&Watch>, u64, bool),
    ) -> Option<Held> {
        let wanted: HashSet<u32> = targets.iter().map(|t| t.dev).collect();
        self.last.retain(|dev, _| wanted.contains(dev));
        self.unstick(table);
        self.drain(None);
        if let Some((_, current)) = self.busy {
            // A walk started since the last scan's deadline may have overrun its own.
            if let Some((dev, since)) = current
                && since.elapsed() > WALK_DEADLINE
                && !self.stuck.contains_key(&dev)
            {
                self.stick(dev, table);
            }
            return Some(Held::Busy);
        }
        if pending {
            return Some(Held::Pending);
        }
        let Some(tx) = self.spawn(watch) else {
            return Some(Held::NoThread);
        };
        let targets: Vec<Target> = targets
            .into_iter()
            .filter(|t| !self.stuck.contains_key(&t.dev))
            .collect();
        if targets.is_empty() {
            return None;
        }
        let id = self.next_job;
        self.next_job += 1;
        let job = Job {
            id,
            table: Arc::clone(table),
            targets,
            reach,
            read_at,
        };
        if tx.send(job).is_err() {
            self.thread = None;
            return Some(Held::NoThread);
        }
        self.busy = Some((id, None));
        self.drain(Some(Instant::now() + WALK_DEADLINE));
        if let Some((_, Some((dev, _)))) = self.busy {
            self.stick(dev, table);
        }
        None
    }

    /// The filesystem's usage as last measured, or why it has none.
    #[must_use]
    pub fn usage(&self, dev: u32) -> Option<Result<Usage, Refusal>> {
        if self.stuck.contains_key(&dev) {
            return Some(Err(STUCK));
        }
        self.last.get(&dev).copied()
    }

    /// How many filesystems are stuck.
    #[must_use]
    pub fn stuck(&self) -> usize {
        self.stuck.len()
    }

    /// Starts the thread if it is not running, and gives its job sender.
    fn spawn(&mut self, watch: Option<&Watch>) -> Option<Sender<Job>> {
        if let Some((tx, _)) = &self.thread {
            return Some(tx.clone());
        }
        let (jobs, job_rx) = mpsc::channel::<Job>();
        let (report_tx, reports) = mpsc::channel();
        let walker = Arc::clone(&self.walker);
        let watch = watch.cloned();
        thread::Builder::new()
            .name("storage-usage".into())
            .spawn(move || work(&job_rx, &report_tx, &*walker, watch.as_ref()))
            .ok()?;
        self.thread = Some((jobs.clone(), Mutex::new(reports)));
        Some(jobs)
    }

    /// Takes the thread's reports: those already in, or, with `until`, until the job
    /// outstanding ends or that instant passes.
    fn drain(&mut self, until: Option<Instant>) {
        let Some((_, reports)) = &self.thread else {
            return;
        };
        let Ok(reports) = reports.lock() else {
            return;
        };
        loop {
            let report = match until {
                None => reports.try_recv().ok(),
                Some(at) => {
                    if self.busy.is_none() {
                        return;
                    }
                    match reports.recv_timeout(at.saturating_duration_since(Instant::now())) {
                        Ok(r) => Some(r),
                        Err(RecvTimeoutError::Timeout) => return,
                        Err(RecvTimeoutError::Disconnected) => None,
                    }
                }
            };
            let Some(report) = report else {
                return;
            };
            match report {
                Report::Start(job, dev) => {
                    if let Some((id, current)) = &mut self.busy
                        && *id == job
                    {
                        *current = Some((dev, Instant::now()));
                    }
                }
                Report::Done(job, dev, result) => {
                    if let Some((id, current)) = &mut self.busy
                        && *id == job
                    {
                        *current = None;
                    }
                    if !self.stuck.contains_key(&dev) {
                        self.last.insert(dev, result);
                    }
                }
                Report::End(job) => {
                    if self.busy.is_some_and(|(id, _)| id == job) {
                        self.busy = None;
                    }
                }
            }
        }
    }

    /// Marks `dev` stuck with its mounts as `table` holds them.
    fn stick(&mut self, dev: u32, table: &MountTable) {
        self.stuck.insert(dev, mounts_of(dev, table));
        self.last.remove(&dev);
    }

    /// Forgets each stuck filesystem whose mounts have changed since it stuck.
    fn unstick(&mut self, table: &MountTable) {
        self.stuck
            .retain(|&dev, then| *then == mounts_of(dev, table));
    }
}

impl Default for Usages {
    fn default() -> Self {
        Self::new()
    }
}

/// The ids and mount points of `dev`'s mounts in `table`.
fn mounts_of(dev: u32, table: &MountTable) -> Vec<(u64, Vec<u8>)> {
    table
        .mounts
        .iter()
        .filter(|m| m.dev == dev)
        .map(|m| (m.id, m.point.clone()))
        .collect()
}

/// The walk thread: each job's targets in turn, each through its first mounts until one
/// measures it, giving the job up when the table changes.
fn work(jobs: &Receiver<Job>, reports: &Sender<Report>, walker: &Walk, watch: Option<&Watch>) {
    for job in jobs {
        let changed = || watch.is_some_and(|w| w.poll() != job.read_at);
        for target in &job.targets {
            if changed() {
                break;
            }
            if reports.send(Report::Start(job.id, target.dev)).is_err() {
                return;
            }
            let mut result = Err("no mount to walk");
            for mount in target.mounts.iter().take(WALK_TRIES) {
                result = walker(&job.table, mount, job.reach, &changed);
                if result.is_ok() || result == Err(walk::TABLE_CHANGED) {
                    break;
                }
            }
            if result == Err(walk::TABLE_CHANGED) {
                break;
            }
            if reports
                .send(Report::Done(job.id, target.dev, result))
                .is_err()
            {
                return;
            }
        }
        if reports.send(Report::End(job.id)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests;
