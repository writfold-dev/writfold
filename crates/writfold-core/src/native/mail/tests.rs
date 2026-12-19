//! The routing table over every small count, and the end of a turn.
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
fn everything_waiting_at_the_end_bounces() {
    for waiting in [0, 1, 2, 64, u32::MAX] {
        assert_eq!(
            at_end(waiting),
            Settled {
                bounced: waiting,
                kept: 0
            }
        );
    }
}
