use super::*;

fn at(ms: u64) -> Now {
    Now {
        ms,
        ..Now::default()
    }
}

/// A turn at work from 0 to `end`, then ended `how`: whether it rang, and
/// whether it rang again.
fn twice(end: u64, how: Ended, bell: Bell) -> (bool, bool) {
    let mut presence = Presence::default();
    presence.tell(
        Now {
            working: true,
            ..at(0)
        },
        bell,
    );
    let ended = Now {
        ended: Some(how),
        ..at(end)
    };
    let rang = presence.tell(ended, bell).ring;
    (rang, presence.tell(ended, bell).ring)
}

#[test]
fn a_box_rings_once_and_only_after_a_minute_without_a_key() {
    let asking = |ms| Now {
        working: true,
        asking: true,
        ..at(ms)
    };
    for (after, rings) in [(59_000, false), (61_000, true)] {
        let mut presence = Presence::default();
        presence.key();
        presence.tell(at(1_000), Bell::All);
        let now = asking(1_000 + after);
        assert_eq!(presence.tell(now, Bell::All).ring, rings, "{after}");
        // Still asking an hour later: nothing.
        assert!(!presence.tell(asking(3_600_000), Bell::All).ring);
    }
    // A key just before the box: it is seen.
    let mut presence = Presence::default();
    presence.tell(at(0), Bell::All);
    presence.key();
    assert!(!presence.tell(asking(900_000), Bell::All).ring);
    // The next box is another thing.
    presence.tell(at(900_001), Bell::All);
    assert!(presence.tell(asking(1_000_000), Bell::All).ring);
}

#[test]
fn a_long_turn_and_an_unanswered_one_ring_at_their_end() {
    let (six, two) = (360_000, 120_000);
    assert_eq!(twice(six, Ended::Settled, Bell::All), (true, false));
    assert_eq!(twice(two, Ended::Settled, Bell::All), (false, false));
    for how in [Ended::Interrupted, Ended::Unsettled, Ended::Held] {
        assert_eq!(twice(two, how, Bell::All), (true, false), "{how:?}");
        // Not with a key in the last minute.
        assert_eq!(twice(30_000, how, Bell::All), (false, false), "{how:?}");
    }
    for bell in [Bell::Asking, Bell::Off] {
        assert_eq!(twice(six, Ended::Settled, bell), (false, false));
        assert_eq!(twice(six, Ended::Held, bell), (false, false));
    }
    let asks = Now {
        asking: true,
        ..at(100_000)
    };
    assert!(Presence::default().tell(asks, Bell::Asking).ring);
    assert!(!Presence::default().tell(asks, Bell::Off).ring);
}

#[test]
fn a_start_is_no_turn_and_the_title_is_written_when_the_word_changes() {
    let mut presence = Presence::default();
    let starting = Now {
        starting: true,
        ..at(0)
    };
    assert_eq!(
        presence.tell(starting, Bell::All).title,
        Some(Word::Working)
    );
    let up = Now {
        ended: Some(Ended::Held),
        ..at(400_000)
    };
    let told = presence.tell(up, Bell::All);
    assert_eq!((told.title, told.ring), (Some(Word::Idle), false));
    assert_eq!(presence.tell(up, Bell::All).title, None);
    presence.retitle();
    assert_eq!(presence.tell(up, Bell::All).title, Some(Word::Idle));
}

/// Over states in any order: one word holds, each for its own reason.
#[test]
fn exactly_one_word_holds() {
    let mut seed = 0x9e37_79b9_u64;
    let mut presence = Presence::default();
    let mut titled = None;
    for step in 0..20_000_u64 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let bit = |at: u32| seed >> (40 + at) & 1 == 1;
        let now = Now {
            ms: step * 1_000,
            working: bit(0),
            starting: bit(1),
            asking: bit(2),
            ended: None,
            session: None,
        };
        titled = presence.tell(now, Bell::All).title.or(titled);
        let busy = now.working || now.starting;
        let holds = [
            (Word::Asking, now.asking),
            (Word::Working, !now.asking && busy),
            (Word::Idle, !now.asking && !busy),
        ];
        let said: Vec<Word> = (holds.iter())
            .filter(|(_, holds)| *holds)
            .map(|(word, _)| *word)
            .collect();
        assert_eq!(said, [word(busy, now.asking)], "{now:?}");
        assert_eq!(titled, said.first().copied(), "{now:?}");
    }
}

#[test]
fn a_folder_name_puts_no_control_into_the_title() {
    let said = title(Some("~/src/harbor"), Word::Idle);
    assert_eq!(said, "harbor \u{b7} idle");
    assert_eq!(title(None, Word::Asking), "writfold \u{b7} asking");
    assert_eq!(
        title(Some("~/src/harbor"), Word::Waiting),
        "harbor \u{b7} waiting"
    );
    assert_eq!(
        title(Some("~/src/harbor"), Word::Held),
        "harbor \u{b7} held"
    );
    let odd = title(Some("~/a\x07b\x1b]0;c\nd\u{9c}e"), Word::Working);
    assert!(!odd.chars().any(char::is_control), "{odd:?}");
}

#[test]
fn held_rings_once_after_away_and_wake_never_rings() {
    let mut p = Presence::default();
    p.key();
    p.tell(at(1_000), Bell::Asking);
    // Entering Waiting does not ring.
    let wait = Now {
        session: Some(Word::Waiting),
        ..at(100_000)
    };
    let t = p.tell(wait, Bell::All);
    assert_eq!((t.title, t.ring), (Some(Word::Waiting), false));
    // Wake starts Working: never rings.
    let wake = Now {
        working: true,
        session: Some(Word::Working),
        ..at(120_000)
    };
    let t = p.tell(wake, Bell::All);
    assert_eq!((t.title, t.ring), (Some(Word::Working), false));
    // Coming to Held rings once after 60s without a key, never under Bell::Off.
    let held = Now {
        session: Some(Word::Held),
        ..at(130_000)
    };
    let t = p.tell(held, Bell::Asking);
    assert_eq!((t.title, t.ring), (Some(Word::Held), true));
    assert!(!p.tell(held, Bell::Asking).ring);
    let mut off = Presence::default();
    assert!(!off.tell(held, Bell::Off).ring);
}

#[test]
fn typing_grace_holds_at_59s_and_releases_at_61s() {
    let mut p = Presence::default();
    p.key();
    p.tell(at(10_000), Bell::All);
    assert!(p.typing_active(69_000, true), "59s after key holds wake");
    assert_eq!(p.typing_grace_due(69_000, true), Some(70_000));
    assert!(
        !p.typing_active(71_000, true),
        "61s after key releases wake"
    );
    assert_eq!(p.typing_grace_due(71_000, true), None);
    assert!(
        !p.typing_active(15_000, false),
        "empty prompt without draft/list/screen does not hold"
    );
}
