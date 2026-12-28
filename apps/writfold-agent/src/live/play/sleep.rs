//! How the loop sleeps (#1793): until something comes, or something is due.
use super::*;

/// The longest sleep. Every source wakes the loop and every deadline is
/// named ([`Present::due`]), so nothing should wait for this. One that was
/// forgotten waits no longer, and is counted (`/status`).
const LONGEST_MS: u64 = 2_000;

/// Sleep until something comes, the first of `due`, or the longest sleep's end: what came,
/// and whether only that end did.
pub(super) fn sleep(
    (keys, present): (&edge::Keys, &Present),
    started: Instant,
    (now_ms, due): (u64, &[Option<u64>]),
) -> (Option<Input>, bool) {
    let due = due.iter().flatten().copied().min();
    let longest = now_ms.saturating_add(LONGEST_MS);
    let until = due.map_or(longest, |at| at.min(longest));
    let until = started + Duration::from_millis(until);
    present.shared.sleeps(until);
    let input = edge::wait_until(keys, until);
    let slow = input.is_none() && due.is_none_or(|at| at > longest);
    (input, slow)
}
