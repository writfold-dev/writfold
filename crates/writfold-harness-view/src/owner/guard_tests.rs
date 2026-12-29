//! Ground-case tests mirroring stale `ctrl+g`, draft lock, standstill vs
//! return, Enter guard, and `due` `example`s in `proofs/owner/Owner.lean` (#1795).
use super::*;

fn key(k: Key, came: u64, read: u64) -> Event {
    Event::Key { key: k, came, read }
}

fn asked() -> Vec<Event> {
    vec![
        Event::Asks { id: 1, now: 0 },
        Event::Made { n: 1, now: 0 },
        Event::Wrote { n: 1, now: 0 },
    ]
}

fn run_asked(extra: &[Event]) -> Vec<Out> {
    let mut events = asked();
    events.extend_from_slice(extra);
    run(idle(), events).1
}

#[test]
fn stale_ctrl_g_keeps_box_and_drops_following_enter() {
    use Out::{Box as B, Nothing as N, Prompt as P};
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    let keep = [
        Event::Asks { id: 1, now: 0 },
        m(1, 100),
        w(1, 100),
        m(2, 1100),
        w(2, 1100),
        key(Key::Toggle, 50, 1200),
        m(3, 1300),
        w(3, 1300),
        key(Key::Char(1), 1310, 1311),
    ];
    let mut want = vec![N; 8];
    want.push(B {
        id: 1,
        key: Key::Char(1),
    });
    assert_eq!(run(idle(), keep).1, want);
    let drop_enter = [
        key(Key::Char(97), 0, 0),
        Event::Asks { id: 1, now: 5 },
        m(1, 1000),
        w(1, 1000),
        key(Key::Toggle, 900, 1100),
        key(Key::Enter, 1200, 1201),
        key(Key::Enter, 1600, 1601),
    ];
    assert_eq!(run(idle(), drop_enter).1, vec![P, N, N, N, N, N, P]);
}

#[test]
fn erased_draft_still_locks_and_standstill_vs_return() {
    use Out::{Box as B, Nothing as N, Prompt as P, Taken as T};
    let y = Key::Char(121);
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    assert_eq!(
        run_asked(&[
            key(Key::Char(97), 500, 500),
            key(Key::Erase, 600, 600),
            m(2, 5000),
            w(2, 5000),
            key(y, 6000, 6000),
        ]),
        vec![N, N, N, P, P, N, N, P]
    );
    assert_eq!(
        run_asked(&[
            m(2, 1000),
            w(2, 1000),
            Event::Stood { now: 1500 },
            key(y, 2000, 2000),
        ]),
        vec![N, N, N, N, N, N, P]
    );
    assert_eq!(
        run_asked(&[
            key(Key::Toggle, 100, 100),
            m(2, 200),
            w(2, 200),
            Event::Stood { now: 1500 },
            key(y, 2000, 2000),
        ]),
        vec![N, N, N, T, N, N, N, B { id: 1, key: y }]
    );
}

#[test]
fn lend_or_stop_return_requires_new_frame_and_drops_old_enter() {
    use Out::{Box as B, Nothing as N, Prompt as P, Taken as T};
    let y = Key::Char(121);
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    assert_eq!(
        run_asked(&[
            key(Key::Toggle, 100, 100),
            m(2, 200),
            w(2, 200),
            Event::Back { now: 5000 },
            key(y, 300, 5001),
        ]),
        vec![N, N, N, T, N, N, N, P]
    );
    assert_eq!(
        run_asked(&[
            key(Key::Toggle, 100, 100),
            m(2, 200),
            w(2, 200),
            Event::Back { now: 5000 },
            key(Key::Enter, 300, 5001),
            m(3, 5002),
            w(3, 5003),
            key(y, 5010, 5011),
        ]),
        vec![N, N, N, T, N, N, N, N, N, N, B { id: 1, key: y }]
    );
}

#[test]
fn enter_guard_one_second_and_held_enter_hold_300ms() {
    use Out::{Box as B, Nothing as N, Prompt as P, Taken as T};
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    let events = [
        key(Key::Char(97), 0, 0),
        Event::Asks { id: 1, now: 5 },
        m(1, 10),
        w(1, 10),
        key(Key::Toggle, 100, 100),
        m(2, 200),
        w(2, 200),
        key(Key::Enter, 300, 300),
        Event::Gone { now: 310 },
        key(Key::Enter, 320, 320),
        key(Key::Char(98), 330, 330),
        key(Key::Enter, 1309, 1310),
        key(Key::Enter, 1609, 1610),
        key(Key::Enter, 1910, 1911),
    ];
    let want = vec![
        P,
        N,
        N,
        N,
        T,
        N,
        N,
        B {
            id: 1,
            key: Key::Enter,
        },
        N,
        N,
        P,
        N,
        N,
        P,
    ];
    assert_eq!(run(idle(), events).1, want);
}

#[test]
fn in_flight_frame_and_next_box_guard_enter() {
    use Out::{Nothing as N, Prompt as P};
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    assert_eq!(
        run_asked(&[
            m(2, 1000),
            Event::Gone { now: 1001 },
            w(2, 1002),
            key(Key::Enter, 1010, 1010),
        ]),
        vec![N; 7]
    );
    assert_eq!(
        run_asked(&[
            m(2, 1000),
            w(2, 1000),
            Event::Asks { id: 2, now: 1050 },
            key(Key::Enter, 1100, 1100),
            m(3, 1100),
            w(3, 1100),
            key(Key::Char(121), 1200, 1200),
        ]),
        vec![N, N, N, N, N, N, N, N, N, P]
    );
    assert_eq!(
        run_asked(&[Event::Gone { now: 50 }, key(Key::Enter, 100, 100)]),
        vec![N, N, N, N, P]
    );
}

#[test]
fn due_examples_and_saturating_bounds() {
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    assert_eq!(due(&run(idle(), asked()).0), Some(1000));
    let s1 = run(
        idle(),
        [
            key(Key::Esc, 100, 100),
            Event::Asks { id: 1, now: 0 },
            m(1, 0),
            w(1, 0),
        ],
    )
    .0;
    assert_eq!(due(&s1), Some(1100));
    let s2 = run(
        idle(),
        [
            key(Key::Esc, 100, 100),
            Event::Asks { id: 1, now: 0 },
            m(1, 500),
            w(1, 500),
        ],
    )
    .0;
    assert_eq!(due(&s2), Some(1500));
    let s3 = run(
        idle(),
        asked()
            .into_iter()
            .chain([key(Key::Char(97), 500, 500), key(Key::Erase, 600, 600)]),
    )
    .0;
    assert_eq!(due(&s3), None);
    let near_max = run(
        idle(),
        [
            Event::Asks {
                id: 1,
                now: u64::MAX - 5,
            },
            m(1, u64::MAX - 5),
            w(1, u64::MAX - 5),
        ],
    )
    .0;
    assert_eq!(due(&near_max), Some(u64::MAX));
}
