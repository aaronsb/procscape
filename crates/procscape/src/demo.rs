//! A synthetic field of 1,040 towers (the reference process count) for previews without a
//! collector. It feeds the same [`towers`](crate::towers) path as live data.

use std::sync::mpsc::Sender;

use procscape_protocol::ProcessId;

use crate::{
    palette,
    towers::{FOOTPRINT, FeedEvent, TowerSpec},
};

/// Demo field size: 40 × 26 = 1,040 towers.
const COLUMNS: u32 = 40;
const ROWS: u32 = 26;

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

/// Sends one reset holding the whole demo field.
pub fn feed(tx: &Sender<FeedEvent>) {
    let towers = (0..COLUMNS * ROWS)
        .map(|i| {
            let h = hash(u64::from(i));
            TowerSpec {
                id: ProcessId {
                    pid: i,
                    start_ticks: 0,
                },
                category: usize::try_from(h % palette::CATEGORIES.len() as u64).unwrap_or(0),
                // Most towers modest, a few tall.
                height: 1.0 + 15.0 * unit(hash(h)).powi(3),
                width: FOOTPRINT * (0.7 + 0.8 * unit(hash(h ^ 1))),
            }
        })
        .collect();
    let _ = tx.send(FeedEvent::Reset {
        columns: COLUMNS,
        towers,
    });
}
