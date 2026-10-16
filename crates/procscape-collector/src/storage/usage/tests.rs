//! Tests of [`super`]: the deadline, stuck filesystems and a table that changes.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use procscape_protocol::{FsKind, Usage};

use super::{Held, STUCK, Target, Usages, WALK_DEADLINE, Watch};
use crate::storage::{
    mountinfo::{Mount, MountTable},
    walk::TABLE_CHANGED,
};

fn mount(id: u64, dev: u32) -> Mount {
    Mount {
        id,
        parent: 1,
        dev,
        major: 0,
        point: format!("/m{dev}").into_bytes(),
        fstype: b"tmpfs".to_vec(),
        kind: Some(FsKind::Memory),
        source: Vec::new(),
        read_only: false,
        upperdir: None,
        user_id: None,
    }
}

fn table(mounts: Vec<Mount>) -> Arc<MountTable> {
    Arc::new(MountTable::of(mounts))
}

fn targets(table: &MountTable) -> Vec<Target> {
    table
        .mounts
        .iter()
        .map(|m| Target {
            dev: m.dev,
            mounts: vec![m.clone()],
        })
        .collect()
}

/// A usage whose size names the device, to tell results apart.
fn usage(dev: u32) -> Usage {
    Usage {
        size: u64::from(dev),
        used: 0,
        available: 0,
    }
}

#[test]
fn should_mark_a_walk_that_overruns_stuck_and_not_walk_it_again_until_its_mounts_change() {
    // Device 2's first walk waits until the test lets it go, as a FUSE-served loop device
    // would; every other walk returns at once.
    let (release, gate) = std::sync::mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let walks = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&walks);
    let mut usages = Usages::with_walker(Arc::new(move |_, m: &Mount, _, _| {
        counted.fetch_add(1, Ordering::SeqCst);
        if m.dev == 2 && m.id == 2 {
            let _ = gate.lock().unwrap().recv();
        }
        Ok(usage(m.dev))
    }));
    let t = table(vec![mount(1, 1), mount(2, 2), mount(3, 3)]);

    let started = std::time::Instant::now();
    assert_eq!(
        usages.measure(&t, targets(&t), None, (None, 0, false)),
        None
    );
    assert!(
        started.elapsed() < WALK_DEADLINE * 5,
        "the scan waited only to the deadline: {:?}",
        started.elapsed()
    );
    assert_eq!(usages.usage(1), Some(Ok(usage(1))));
    assert_eq!(usages.usage(2), Some(Err(STUCK)), "sent with no usage");
    assert_eq!(usages.usage(3), None, "not reached yet");
    assert_eq!(usages.stuck(), 1);

    // While the stuck walk has not returned, no other starts.
    assert_eq!(
        usages.measure(&t, targets(&t), None, (None, 0, false)),
        Some(Held::Busy)
    );
    let before = walks.load(Ordering::SeqCst);
    release.send(()).unwrap();
    // The thread finishes the job: device 3 is measured, device 2's late result ignored.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while usages.measure(&t, targets(&t), None, (None, 0, false)) == Some(Held::Busy) {
        assert!(std::time::Instant::now() < until, "the job never ended");
        std::thread::yield_now();
    }
    assert!(walks.load(Ordering::SeqCst) > before);
    assert_eq!(usages.usage(3), Some(Ok(usage(3))));
    assert_eq!(
        usages.usage(2),
        Some(Err(STUCK)),
        "still stuck: its mounts have not changed"
    );

    // Device 2 is mounted again: a new mount, so it is walked again, and measured.
    let t = table(vec![mount(1, 1), mount(7, 2), mount(3, 3)]);
    assert_eq!(
        usages.measure(&t, targets(&t), None, (None, 0, false)),
        None
    );
    assert_eq!(usages.usage(2), Some(Ok(usage(2))));
    assert_eq!(usages.stuck(), 0);
}

#[test]
fn should_measure_nothing_while_a_change_to_the_table_is_pending() {
    let walks = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&walks);
    let mut usages = Usages::with_walker(Arc::new(move |_, m: &Mount, _, _| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(usage(m.dev))
    }));
    let t = table(vec![mount(1, 1)]);
    assert_eq!(
        usages.measure(&t, targets(&t), None, (None, 0, false)),
        None
    );
    assert_eq!(walks.load(Ordering::SeqCst), 1);
    assert_eq!(
        usages.measure(&t, targets(&t), None, (None, 0, true)),
        Some(Held::Pending)
    );
    assert_eq!(walks.load(Ordering::SeqCst), 1, "no walk while pending");
    assert_eq!(
        usages.usage(1),
        Some(Ok(usage(1))),
        "the last usage is kept"
    );
}

#[test]
fn should_give_a_job_up_when_the_held_table_reports_a_change() {
    let Some(watch) = Watch::open() else {
        return;
    };
    let read_at = watch.poll();
    let walks = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&walks);
    let changer = watch.clone();
    let mut usages = Usages::with_walker(Arc::new(move |_, m: &Mount, _, changed| {
        counted.fetch_add(1, Ordering::SeqCst);
        // A mount is made while the first filesystem is walked.
        changer.report_change();
        if changed() {
            return Err(TABLE_CHANGED);
        }
        Ok(usage(m.dev))
    }));
    let t = table(vec![mount(1, 1), mount(2, 2)]);
    assert_eq!(
        usages.measure(&t, targets(&t), None, (Some(&watch), read_at, false)),
        None
    );
    assert_eq!(walks.load(Ordering::SeqCst), 1, "the job stops at once");
    assert_eq!(usages.usage(1), None, "no result from a changed table");
    assert_eq!(usages.usage(2), None, "the rest not walked");
}
