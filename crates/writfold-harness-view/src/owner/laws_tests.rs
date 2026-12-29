//! Ground-case tests mirroring the key-routing and frame `example`s in
//! `proofs/owner/Owner.lean` (#1795, RFC `2026-12-27-one-owner-of-the-screen`).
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
fn quiet_second_and_two_event_made_wrote_split() {
    use Out::{Box as B, Nothing as N, Prompt as P};
    let y = Key::Char(121);
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    assert_eq!(
        run_asked(&[m(2, 1000), w(2, 1000), key(y, 1000, 1001)]),
        vec![N, N, N, N, N, B { id: 1, key: y }]
    );
    assert_eq!(
        run_asked(&[m(2, 500), w(2, 500), key(y, 600, 600)]),
        vec![N, N, N, N, N, P]
    );
    assert_eq!(run_asked(&[key(y, 2000, 2000)]), vec![N, N, N, P]);
    assert_eq!(
        run_asked(&[m(2, 1500), w(2, 1500), key(y, 1400, 1600)]),
        vec![N, N, N, N, N, P]
    );
}

#[test]
fn word_gives_only_what_its_frame_drew_and_skipped_frame_gives() {
    use Out::{Box as B, Nothing as N, Prompt as P};
    let y = Key::Char(121);
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    assert_eq!(
        run_asked(&[m(2, 900), w(2, 1005), key(y, 1010, 1010)]),
        vec![N, N, N, N, N, P]
    );
    assert_eq!(
        run_asked(&[m(2, 900), m(3, 1000), w(2, 1005), key(y, 1010, 1010)]),
        vec![N, N, N, N, N, N, P]
    );
    assert_eq!(
        run_asked(&[m(2, 1000), m(3, 1001), w(3, 1002), key(y, 1003, 1003)]),
        vec![N, N, N, N, N, N, B { id: 1, key: y }]
    );
}

#[test]
fn prompt_key_takes_keyboard_back_and_restarts_quiet() {
    use Out::{Box as B, Nothing as N, Prompt as P};
    let y = Key::Char(121);
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    assert_eq!(
        run_asked(&[
            m(2, 1000),
            key(Key::Esc, 1001, 1002),
            w(2, 1005),
            key(y, 1010, 1010),
        ]),
        vec![N, N, N, N, P, N, P]
    );
    assert_eq!(
        run_asked(&[
            key(Key::Esc, 500, 500),
            m(2, 1000),
            w(2, 1000),
            key(y, 1100, 1100),
        ]),
        vec![N, N, N, P, N, N, P]
    );
    assert_eq!(
        run_asked(&[
            key(Key::Esc, 500, 500),
            m(2, 1500),
            w(2, 1500),
            key(y, 1600, 1600),
        ]),
        vec![N, N, N, P, N, N, B { id: 1, key: y }]
    );
}

#[test]
fn older_key_and_waiting_frame_take_keyboard_back() {
    use Out::{Nothing as N, Prompt as P};
    let y = Key::Char(121);
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    assert_eq!(
        run_asked(&[
            m(2, 1000),
            w(2, 1000),
            key(Key::Esc, 900, 1010),
            key(y, 1050, 1050),
        ]),
        vec![N, N, N, N, N, P, P]
    );
    let events = [
        Event::Asks { id: 1, now: 0 },
        m(1, 100),
        w(1, 100),
        m(2, 1100),
        w(2, 1100),
        m(3, 900),
        w(3, 1300),
        key(Key::Char(1), 1310, 1311),
    ];
    assert_eq!(run(idle(), events).1, vec![N, N, N, N, N, N, N, P]);
}

#[test]
fn lists_keep_keyboard_and_ctrl_g_closes_list() {
    use Out::{Box as B, Nothing as N, Prompt as P, Taken as T};
    let y = Key::Char(121);
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    let list_first = [
        key(Key::Down, 0, 0),
        Event::Asks { id: 1, now: 5 },
        m(1, 10),
        w(1, 10),
        m(2, 2000),
        w(2, 2000),
        key(y, 4000, 4000),
    ];
    assert_eq!(run(idle(), list_first).1, vec![P, N, N, N, N, N, P]);
    assert_eq!(
        run_asked(&[
            key(Key::Toggle, 100, 100),
            m(2, 200),
            w(2, 200),
            Event::Press { read: 300 },
            key(y, 400, 400),
        ]),
        vec![N, N, N, T, N, N, P, P]
    );
    let toggle_list = [
        key(Key::Down, 0, 0),
        Event::Asks { id: 1, now: 5 },
        m(1, 10),
        w(1, 10),
        key(Key::Toggle, 100, 100),
        m(2, 200),
        w(2, 200),
        key(y, 300, 300),
    ];
    assert_eq!(
        run(idle(), toggle_list).1,
        vec![P, N, N, N, T, N, N, B { id: 1, key: y }]
    );
}

#[test]
fn ctrl_g_gives_on_next_frame_and_second_gives_back() {
    use Out::{Box as B, Given as G, Nothing as N, Prompt as P, Taken as T};
    let y = Key::Char(121);
    let m = |n, now| Event::Made { n, now };
    let w = |n, now| Event::Wrote { n, now };
    let events = [
        key(Key::Char(97), 0, 0),
        Event::Asks { id: 1, now: 5 },
        m(1, 10),
        w(1, 10),
        m(2, 4000),
        w(2, 4000),
        key(y, 5000, 5000),
        key(Key::Toggle, 6000, 6000),
        m(3, 6001),
        w(3, 6001),
        key(y, 6002, 6002),
        key(Key::Toggle, 6003, 6003),
    ];
    assert_eq!(
        run(idle(), events).1,
        vec![P, N, N, N, N, N, P, T, N, N, B { id: 1, key: y }, G]
    );
    assert_eq!(
        run_asked(&[
            m(2, 400),
            key(Key::Toggle, 500, 500),
            w(2, 502),
            key(y, 503, 503),
        ]),
        vec![N, N, N, N, T, N, P]
    );
}
