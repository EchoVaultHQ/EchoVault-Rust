use echovault_domain::{Entry, QueueEntryId, SourceId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queue {
    pub(crate) items: Vec<Entry>,
    pub(crate) cursor: Option<usize>,
    pub(crate) original: Option<Vec<QueueEntryId>>,
    pub(crate) repeat: Repeat,
    #[serde(skip)]
    undo: Vec<(QueueEntryId, SourceId)>,
}

impl Queue {
    /// An entire shelf becomes visible in one revision, even for a large collection.
    pub fn collection(items: Vec<Entry>, index: usize, repeat: Repeat) -> Option<Self> {
        let mut seen = std::collections::HashSet::with_capacity(items.len());
        if index >= items.len() || !items.iter().all(|e| seen.insert(e.occurrence)) {
            return None;
        }
        Some(Self {
            items,
            cursor: Some(index),
            repeat,
            ..Self::default()
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.items
    }
    pub fn current_index(&self) -> Option<usize> {
        self.cursor
    }
    /// Visible queue begins with the selected occurrence, wrapping exactly once.
    pub fn displayed(&self, n: usize) -> Option<&Entry> {
        (n < self.items.len())
            .then(|| &self.items[(self.cursor.unwrap_or(0) + n) % self.items.len()])
    }
    pub fn selected(&self) -> Option<&Entry> {
        self.cursor.and_then(|i| self.items.get(i))
    }
    pub fn shuffled(&self) -> bool {
        self.original.is_some()
    }
    pub fn repeat(&self) -> Repeat {
        self.repeat
    }
    pub(crate) fn index(&self, id: QueueEntryId) -> Option<usize> {
        self.items.iter().position(|e| e.occurrence == id)
    }
    pub(crate) fn next(&self, natural: bool) -> Option<usize> {
        let current = self.cursor?;
        if natural && self.repeat == Repeat::One {
            return Some(current);
        }
        if current + 1 < self.items.len() {
            return Some(current + 1);
        }
        (natural && self.repeat == Repeat::All).then_some(0)
    }
    pub(crate) fn remove(&mut self, index: usize) {
        let id = self.items.remove(index).occurrence;
        self.undo.retain(|(occ, _)| *occ != id);
        if let Some(original) = &mut self.original {
            original.retain(|&occ| occ != id);
        }
        self.cursor = self.cursor.and_then(|i| match i.cmp(&index) {
            std::cmp::Ordering::Less => Some(i),
            std::cmp::Ordering::Greater => Some(i - 1),
            std::cmp::Ordering::Equal => None,
        });
    }

    pub(crate) fn insert(&mut self, entry: Entry, next: bool) {
        let id = entry.occurrence;
        if self.selected().is_some_and(|item| item.occurrence == id) {
            return;
        }
        if let Some(i) = self.index(id) {
            self.remove(i);
        }
        if let Some(original) = &mut self.original {
            original.push(id);
        }
        let at = if next {
            self.cursor.map_or(0, |i| i + 1)
        } else {
            self.items.len()
        };
        self.items.insert(at, entry);
    }

    pub(crate) fn shuffle(&mut self, seed: Option<u64>) {
        let selected = self.selected().map(|entry| entry.occurrence);
        if let Some(mut rng) = seed {
            self.original
                .get_or_insert_with(|| self.items.iter().map(|item| item.occurrence).collect());
            let first = if let Some(i) = self.cursor {
                self.items.swap(0, i);
                1
            } else {
                0
            };
            // Fisher-Yates using a reproducible SplitMix64 stream and rejection sampling.
            for i in (first + 1..self.items.len()).rev() {
                let n = (i - first + 1) as u64;
                let offset = loop {
                    rng = rng.wrapping_add(0x9e3779b97f4a7c15);
                    let mut v = rng;
                    v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
                    v = (v ^ (v >> 27)).wrapping_mul(0x94d049bb133111eb);
                    v ^= v >> 31;
                    if v >= n.wrapping_neg() % n {
                        break (v % n) as usize;
                    }
                };
                self.items.swap(i, first + offset);
            }
        } else if let Some(original) = self.original.take() {
            let rank: HashMap<_, _> = original
                .into_iter()
                .enumerate()
                .map(|(i, id)| (id, i))
                .collect();
            self.items.sort_by_key(|entry| rank[&entry.occurrence]);
        }
        self.cursor = selected.and_then(|id| self.index(id));
    }

    pub(crate) fn pin(&mut self, id: QueueEntryId, source: SourceId) {
        if let Some(i) = self.index(id) {
            let old = std::mem::replace(&mut self.items[i].source, source);
            if self.undo.len() == 64 {
                self.undo.remove(0);
            }
            self.undo.push((id, old));
        }
    }
    pub(crate) fn undo(&mut self) -> Option<usize> {
        let (id, source) = self.undo.pop()?;
        let i = self.index(id)?;
        self.items[i].source = source;
        Some(i)
    }
}
