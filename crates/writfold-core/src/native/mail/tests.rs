//! The routing table over every small count, and the two-step mail queue (#1844).
use super::*;

#[test]
fn mail_is_queued_only_for_exactly_one_live_holder() {
    for live in 0..6 {
        for ended in 0..6 {
            let want = match (live, ended) {
                (1, _) => Route::Queue,
                (l, _) if l > 1 => Route::Ambiguous,
                (_, e) if e > 0 => Route::Ended,
                _ => Route::Unknown,
            };
            assert_eq!(route(live, ended), want, "{live} live {ended} ended");
            assert_eq!(route(live, ended) == Route::Queue, live == 1);
        }
    }
}

#[test]
fn two_step_box_accepts_takes_partitions_and_closes_in_order() {
    assert!(accept_send(true, 0, 64));
    assert!(!accept_send(true, 64, 64));
    assert!(!accept_send(false, 0, 64));
    assert!(can_take(0));
    assert!(!can_take(1));
    let (del, ret) = partition_held(&[10, 20, 30, 40], &[true, false, true]);
    assert_eq!(del, [10, 30]);
    assert_eq!(ret, [20, 40]);
    assert_eq!(close_box(&[1, 2], &[3, 4]), [1, 2, 3, 4]);
    assert_eq!(close_box(&[], &[5]), [5]);
}
