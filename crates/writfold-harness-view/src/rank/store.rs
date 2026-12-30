//! Contiguous candidate store and incremental sliced matcher (#1688):
//! - Lowercase bytes and original bytes stored once in contiguous runs on
//!   arrival, with each name's byte offset and 64-bit letter set.
//! - Incremental narrowing (K1): a key extending the last complete answer
//!   reads only its matched candidate indices.
//! - Zero allocations per key once buffers have the source's size (K2).
//! - Letter bitmask skips candidates lacking a typed letter unread (K3).
//! - Slicing in batches of [`SLICE_SIZE`] (8,192) candidates so newer letters
//!   preempt stale work between slices (K5).
use super::bytes::{class_passes, fold_into, low, name_at, set_of};
use super::{Class, KEPT};
use std::collections::BTreeSet;

/// K5: the names thread matches in slices of 8,192 candidates and checks for
/// newer letters between slices.
pub const SLICE_SIZE: usize = 8_192;

/// K6: the input thread matches at most 1,024 candidates per key itself.
pub const INPUT_MATCH_CAP: usize = 1_024;

/// Initial capacity reserved for query byte buffers so typing keys does not
/// allocate (K2).
const QUERY_CAP: usize = 64;

/// Contiguous candidate store built once when candidates arrive, kept in the
/// source's own order.
#[derive(Clone, Debug, Default)]
pub struct Store {
    /// Every candidate's folded (lowercase) bytes in one contiguous run.
    bytes: Vec<u8>,
    /// Every candidate's original UTF-8 bytes in one contiguous run, sharing
    /// exact byte offsets with `bytes`.
    raw: Vec<u8>,
    /// End byte offset in `bytes` / `raw` for each candidate.
    ends: Vec<u32>,
    /// Absolute byte offset where each candidate's name begins.
    names: Vec<u32>,
    /// 64-bit letter set of each candidate's folded bytes (K3).
    sets: Vec<u64>,
}

impl Store {
    /// Build a store preserving the order of `paths`.
    pub fn of(paths: &[String]) -> Self {
        let total_bytes: usize = paths.iter().map(String::len).sum();
        let mut store = Self::with_capacity(paths.len(), total_bytes);
        for path in paths {
            store.push(path);
        }
        store
    }

    /// Build a store preserving the order of string slices.
    pub fn of_strs<'a>(paths: impl ExactSizeIterator<Item = &'a str>) -> Self {
        let count = paths.len();
        let mut store = Self::with_capacity(count, count.saturating_mul(32));
        for path in paths {
            store.push(path);
        }
        store
    }

    /// Build a store for `@` files in the files' own source order: shorter
    /// path first, then lexicographically by path.
    pub fn for_files(files: &BTreeSet<String>) -> Self {
        let mut ordered: Vec<&str> = Vec::with_capacity(files.len());
        let mut total_bytes = 0_usize;
        for path in files {
            total_bytes = total_bytes.saturating_add(path.len());
            ordered.push(path.as_str());
        }
        // `BTreeSet` iterates lexicographically and `sort_by_key` is stable,
        // so sorting by length produces exact `(path.len(), path)` order.
        ordered.sort_by_key(|path| path.len());
        let mut store = Self::with_capacity(ordered.len(), total_bytes);
        for path in ordered {
            store.push(path);
        }
        store
    }

    fn with_capacity(count: usize, bytes: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(bytes),
            raw: Vec::with_capacity(bytes),
            ends: Vec::with_capacity(count),
            names: Vec::with_capacity(count),
            sets: Vec::with_capacity(count),
        }
    }

    fn push(&mut self, path: &str) {
        let start = self.bytes.len();
        let name = name_at(path.as_bytes());
        let mask = if path.is_ascii() {
            let mut set = 0_u64;
            for &byte in path.as_bytes() {
                let lo = low(byte);
                self.bytes.push(lo);
                set |= 1_u64 << (lo & 63);
            }
            set
        } else {
            fold_into(path, &mut self.bytes);
            set_of(self.bytes.get(start..).unwrap_or(&[]))
        };
        self.raw.extend_from_slice(path.as_bytes());
        self.ends
            .push(u32::try_from(self.bytes.len()).unwrap_or(u32::MAX));
        self.names
            .push(u32::try_from(start.saturating_add(name)).unwrap_or(u32::MAX));
        self.sets.push(mask);
    }

    /// Number of candidates stored.
    #[inline]
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    /// Whether the store holds no candidates.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// Folded bytes of candidate `index` and its name offset relative to the
    /// candidate's start.
    #[inline]
    pub fn get(&self, index: u32) -> (&[u8], usize) {
        let (start, end) = self.range(index);
        let name = self
            .names
            .get(index as usize)
            .copied()
            .unwrap_or(0)
            .saturating_sub(u32::try_from(start).unwrap_or(u32::MAX)) as usize;
        (self.bytes.get(start..end).unwrap_or(&[]), name)
    }

    /// Original-case UTF-8 text of candidate `index`.
    #[inline]
    pub fn original(&self, index: u32) -> &str {
        let (start, end) = self.range(index);
        self.raw
            .get(start..end)
            .and_then(|slice| std::str::from_utf8(slice).ok())
            .unwrap_or_default()
    }

    /// 64-bit letter mask of candidate `index`.
    #[inline]
    pub fn set(&self, index: u32) -> u64 {
        self.sets.get(index as usize).copied().unwrap_or(0)
    }

    #[inline]
    fn range(&self, index: u32) -> (usize, usize) {
        let idx = index as usize;
        let start = idx
            .checked_sub(1)
            .and_then(|prev| self.ends.get(prev))
            .copied()
            .unwrap_or(0) as usize;
        let end = self.ends.get(idx).copied().unwrap_or(0) as usize;
        (start, end)
    }
}

/// Counts observed on the last search, used by the K1–K5 gate checks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Stats {
    /// Total candidates matching the query.
    pub matched: usize,
    /// Candidates examined by the search loop (after K1 narrowing).
    pub examined: usize,
    /// Candidates whose bytes were actually read (after K3 mask skip).
    pub read: usize,
    /// Candidates passed over unread on their 8-byte mask (K3).
    pub skipped_by_mask: usize,
    /// Maximum byte-scan passes on any candidate (K4).
    pub max_passes: usize,
    /// Number of slices processed (K5).
    pub slices: usize,
}

/// Reusable incremental, sliced matcher over a [`Store`].
///
/// Keeps two candidate-index buffers (`complete_live` for the last complete
/// query and `working_live` for the in-progress query) so an interrupted
/// query never corrupts the last complete match set and subsequent keys
/// still narrow from it with zero allocations (K1, K2, K5).
#[derive(Clone, Debug, Default)]
pub struct Matcher {
    complete_letters: Vec<u8>,
    complete_live: Vec<u32>,
    has_complete: bool,
    complete_all: bool,
    query: Vec<u8>,
    working_live: Vec<u32>,
    keys: Vec<u64>,
    wanted_mask: u64,
    source_all: bool,
    runs: bool,
    shorter_first: bool,
    cursor: usize,
    total: usize,
    in_progress: bool,
    stats: Stats,
}

impl Matcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Size buffers once for `store` and drop any prior query state. After
    /// this, subsequent keys over `store` allocate zero memory (K2).
    pub fn prepare(&mut self, store: &Store) {
        let n = store.len();
        reserve_exact_min(&mut self.complete_live, n);
        reserve_exact_min(&mut self.working_live, n);
        reserve_exact_min(&mut self.keys, n);
        reserve_exact_min(&mut self.complete_letters, QUERY_CAP);
        reserve_exact_min(&mut self.query, QUERY_CAP);
        self.clear_state();
    }

    /// Forget cached narrowing state without shrinking buffers.
    pub fn clear_state(&mut self) {
        self.complete_letters.clear();
        self.complete_live.clear();
        self.has_complete = false;
        self.complete_all = false;
        self.query.clear();
        self.working_live.clear();
        self.keys.clear();
        self.cursor = 0;
        self.total = 0;
        self.in_progress = false;
        self.stats = Stats::default();
    }

    /// Begin matching `letters` against `store`. Call [`step_slice`] until it
    /// returns `true` (or [`key`] for a single synchronous run).
    pub fn start(&mut self, store: &Store, letters: &str, runs: bool, shorter_first: bool) {
        self.query.clear();
        fold_into(letters, &mut self.query);
        self.keys.clear();
        self.working_live.clear();
        self.wanted_mask = set_of(&self.query);
        self.runs = runs;
        self.shorter_first = shorter_first;
        self.cursor = 0;
        self.stats = Stats::default();
        if self.query.is_empty() {
            // No letters: every candidate matches in pure source order.
            let kept = store.len().min(KEPT);
            for idx in 0..kept {
                self.keys.push(idx as u64);
            }
            self.complete_letters.clear();
            self.complete_live.clear();
            self.has_complete = true;
            self.complete_all = true;
            self.in_progress = false;
            self.stats.matched = store.len();
            return;
        }
        let narrows = self.has_complete
            && !self.complete_all
            && self.query.len() >= self.complete_letters.len()
            && self.query.starts_with(&self.complete_letters);
        self.source_all = !narrows;
        self.total = if narrows {
            self.complete_live.len()
        } else {
            store.len()
        };
        self.in_progress = true;
    }

    /// Process at most `slice_len` candidates of the current search. Returns
    /// `true` once the search has finished and top rows are ready.
    pub fn step_slice(&mut self, store: &Store, slice_len: usize) -> bool {
        if !self.in_progress {
            return true;
        }
        let limit = self.cursor.saturating_add(slice_len.max(1)).min(self.total);
        if limit > self.cursor {
            self.stats.slices = self.stats.slices.saturating_add(1);
        }
        while self.cursor < limit {
            let index = if self.source_all {
                u32::try_from(self.cursor).unwrap_or(u32::MAX)
            } else {
                self.complete_live.get(self.cursor).copied().unwrap_or(0)
            };
            self.cursor = self.cursor.saturating_add(1);
            self.stats.examined = self.stats.examined.saturating_add(1);
            if self.wanted_mask & !store.set(index) != 0 {
                self.stats.skipped_by_mask = self.stats.skipped_by_mask.saturating_add(1);
                continue;
            }
            self.stats.read = self.stats.read.saturating_add(1);
            let (hay, name) = store.get(index);
            let (found, passes) = class_passes(hay, name, &self.query, self.runs);
            if passes > self.stats.max_passes {
                self.stats.max_passes = passes;
            }
            if let Some(class) = found {
                self.working_live.push(index);
                let length = if self.shorter_first {
                    (hay.len().min(0x00FF_FFFF)) as u64
                } else {
                    0
                };
                self.keys.push(pack_key(class, length, index));
            }
        }
        if self.cursor < self.total {
            return false;
        }
        self.finish_current();
        true
    }

    fn finish_current(&mut self) {
        let all = self.keys.len();
        if all > KEPT {
            self.keys.select_nth_unstable(KEPT);
            self.keys.truncate(KEPT);
        }
        self.keys.sort_unstable();
        std::mem::swap(&mut self.complete_live, &mut self.working_live);
        self.complete_letters.clear();
        self.complete_letters.extend_from_slice(&self.query);
        self.has_complete = true;
        self.complete_all = false;
        self.in_progress = false;
        self.stats.matched = all;
    }

    /// Run a complete search for `letters` in one call, returning total matches.
    pub fn key(&mut self, store: &Store, letters: &str, runs: bool, shorter_first: bool) -> usize {
        self.start(store, letters, runs, shorter_first);
        while !self.step_slice(store, SLICE_SIZE) {}
        self.stats.matched
    }

    /// Whether more slices remain for the current search.
    #[inline]
    pub fn in_progress(&self) -> bool {
        self.in_progress
    }

    /// Counts recorded for the current or last completed search.
    #[inline]
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Candidate indices of the top kept rows (at most [`KEPT`]), best first.
    pub fn row_indices(&self) -> impl Iterator<Item = u32> + '_ {
        self.keys
            .iter()
            .map(|&packed| (packed & 0xFFFF_FFFF) as u32)
    }

    /// Original strings of the top kept rows (at most [`KEPT`]), best first.
    pub fn rows<'a>(&'a self, store: &'a Store) -> impl Iterator<Item = &'a str> + 'a {
        self.row_indices().map(|index| store.original(index))
    }

    /// Candidate count held from the last complete search (for narrowing).
    #[inline]
    pub fn complete_len(&self, store: &Store) -> usize {
        if !self.has_complete || self.complete_all {
            store.len()
        } else {
            self.complete_live.len()
        }
    }
}

#[inline]
fn pack_key(class: Class, length: u64, index: u32) -> u64 {
    ((class as u64) << 56) | (length << 32) | u64::from(index)
}

fn reserve_exact_min<T>(vec: &mut Vec<T>, min_cap: usize) {
    if vec.capacity() < min_cap {
        vec.reserve(min_cap.saturating_sub(vec.len()));
    }
}
