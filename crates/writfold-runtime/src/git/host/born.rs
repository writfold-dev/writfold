//! A Git directory's birth time.
use super::{Place, present};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The birth time of `dir` in nanoseconds, 0 where none is known. Read with
/// `statx` itself: a static build's standard library reports none.
pub(super) fn of(dir: &Path) -> u128 {
    use rustix::fs::{AtFlags, CWD, StatxFlags, statx};
    let Ok(found) = statx(CWD, dir, AtFlags::empty(), StatxFlags::BTIME) else {
        return 0;
    };
    if found.stx_mask & StatxFlags::BTIME.bits() == 0 {
        return 0;
    }
    let nanos = u128::from(found.stx_btime.tv_nsec);
    u128::try_from(found.stx_btime.tv_sec).map_or(0, |seconds| {
        seconds.saturating_mul(1_000_000_000).saturating_add(nanos)
    })
}

/// A record's places, a 0 for a birth time filled from the directory there
/// now with the same device and inode, so that the session resumes.
pub(super) fn filled(mut saved: BTreeMap<PathBuf, Place>) -> BTreeMap<PathBuf, Place> {
    for (path, place) in &mut saved {
        let now = present(path);
        place.kept = std::mem::take(&mut place.kept)
            .into_iter()
            .map(|then| match then {
                (device, inode, 0) => (now.iter().copied())
                    .find(|one| (one.0, one.1) == (device, inode))
                    .unwrap_or(then),
                _ => then,
            })
            .collect();
    }
    saved
}
