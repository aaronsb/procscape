//! Storage and file links mirrored from the collector (ADR-203), and what of them the scene
//! is sent: the whole of storage with every process's file links when any changes, and the
//! selected process's file-backed cards when they change.

use std::collections::HashMap;

use procscape_protocol::{Delta, FileLinks, MapState, ProcessFiles, ProcessId, Storage};

use super::Mirror;
use crate::{
    storage::{MappedCard, StorageScene},
    towers::FeedEvent,
};

/// Storage as mirrored here.
#[derive(Default)]
pub(super) struct StorageMirror {
    storage: Storage,
    files: HashMap<ProcessId, FileLinks>,
    at_ms: u64,
    /// Changed since last sent to the scene.
    stale: bool,
    /// The selected process's cards as last sent.
    mapped: Option<(ProcessId, Vec<MappedCard>)>,
    /// Whether any were sent on this connection.
    mapped_sent: bool,
}

impl StorageMirror {
    /// Takes a snapshot's storage and file links in place of the mirrored ones.
    pub(super) fn take(&mut self, storage: Storage, files: ProcessFiles, at_ms: u64) {
        self.storage = storage;
        self.files = files.into_iter().filter(|(_, l)| !l.is_empty()).collect();
        self.at_ms = at_ms;
        self.stale = true;
    }

    /// Applies a delta's storage and file links, those of exited processes dropped.
    pub(super) fn apply(&mut self, delta: &mut Delta) {
        let change = std::mem::take(&mut delta.storage);
        if !change.is_empty() {
            change.apply(&mut self.storage);
            self.at_ms = delta.captured_at_ms;
            self.stale = true;
        }
        for (id, links) in std::mem::take(&mut delta.files) {
            self.stale = true;
            if links.is_empty() {
                self.files.remove(&id);
            } else {
                self.files.insert(id, links);
            }
        }
        for id in &delta.exited {
            self.stale |= self.files.remove(id).is_some();
        }
    }

    /// `id`'s open files per filesystem, each named as the stratum labels it.
    pub(super) fn open_files(&self, id: ProcessId) -> Option<crate::details::OpenFiles> {
        let links = self.files.get(&id)?;
        Some(crate::details::OpenFiles::of(links, |dev| {
            self.storage
                .filesystems
                .iter()
                .find(|f| f.dev == dev)
                .map_or_else(|| format!("{dev:#x}"), crate::storage::layout::fs_label)
        }))
    }

    /// Whether `dev` is a filesystem the collector sent.
    fn holds(&self, dev: u32) -> bool {
        self.storage.filesystems.iter().any(|f| f.dev == dev)
    }
}

impl Mirror {
    /// Storage and every process's file links, when they changed since last sent.
    pub(super) fn storage_changed(&mut self) -> Option<FeedEvent> {
        let mirror = &mut self.storage;
        std::mem::take(&mut mirror.stale).then(|| {
            FeedEvent::Storage(Box::new(StorageScene {
                storage: mirror.storage.clone(),
                files: mirror.files.clone(),
                at_ms: mirror.at_ms,
            }))
        })
    }

    /// The selected process's file-backed cards, when they differ from what was last sent.
    pub(super) fn mapped_changed(&mut self, selected: Option<ProcessId>) -> Option<FeedEvent> {
        let cards = selected.and_then(|id| {
            let record = self.processes.get(&id)?;
            let MapState::Regions(regions) = &record.maps else {
                return Some((id, Vec::new()));
            };
            let regions = regions.0.clone();
            let cards = self.cards(record);
            let stacked = self.stacked(id, cards);
            let mirror = &self.storage;
            Some((
                id,
                MappedCard::of(&regions, &stacked, |dev| mirror.holds(dev)),
            ))
        });
        (!self.storage.mapped_sent || self.storage.mapped != cards).then(|| {
            self.storage.mapped_sent = true;
            self.storage.mapped.clone_from(&cards);
            FeedEvent::Mapped(cards)
        })
    }
}
