//! The laws of the Limits section (#881), over made-up windows. Each names
//! the deliberate break that must fail it.
use super::{Dice, room, texts, wide};
use crate::{
    scene::Scene,
    status::{self, Fields},
    usage::{About, Mood, SignIn, Standing, Tab, body, standing},
};
use writfold_harness::{
    event::{Resets, Stated, View, Window},
    id::AgentId,
};

const NOW: u64 = 1_797_948_120;

/// The rows of the section, one window stated `ago` seconds before `NOW`.
fn section(window: Window, ago: u64, width: usize) -> Vec<String> {
    let mut scene = Scene::default();
    scene.apply(&View::Limits {
        agent: AgentId::MAIN,
        request: 1,
        stated: Stated {
            at: NOW - ago,
            windows: vec![window],
        },
    });
    let about = About {
        now: NOW,
        sign_in: Some(SignIn::Key),
        ..About::default()
    };
    let rows = body(Tab::Overview, &scene, &about, room(width, wide));
    let end = rows.iter().position(|row| row.text.contains("Activity"));
    let rows = &rows[..end.unwrap_or(rows.len())];
    texts(rows).iter().map(|row| (*row).to_owned()).collect()
}

fn metered(rows: &[String]) -> (usize, usize) {
    let of = |glyph: char| {
        (rows.iter())
            .map(|row| row.matches(glyph).count())
            .sum::<usize>()
    };
    (of('▰'), of('▱'))
}

/// Some part of a window, or none of it.
fn any(dice: &mut Dice) -> Window {
    let of = [0, 1, 100, 10_000, 2_000_000][dice.roll(5) as usize];
    let left = match dice.roll(4) {
        0 => 0,
        1 => of,
        2 => of / 25,
        _ => dice.roll(of.max(1)),
    };
    Window {
        name: "tokens".into(),
        length: (dice.roll(2) == 0).then_some(18_000),
        used: (dice.roll(4) == 0)
            .then(|| [0, 1, 9_600, 9_999, 10_000, 12_000][dice.roll(6) as usize]),
        left: (dice.roll(3) > 0).then_some((left, of)),
        resets: (dice.roll(2) == 0).then_some(Resets::At(NOW + 60)),
    }
}

/// No cell is filled only of nothing used, and all only of all of it.
/// Break: round a meter up.
#[test]
fn the_meter_is_honest_at_its_ends() {
    let mut dice = Dice(0x881);
    let mut shown = 0;
    for _ in 0..600 {
        let window = any(&mut dice);
        let (none, all) = match (window.used, window.left) {
            (Some(used), _) => (used >= 10_000, used == 0),
            (None, Some((left, of))) if of > 0 => (left == 0, left >= of),
            _ => continue,
        };
        for width in [60, 79, 90] {
            let (filled, empty) = metered(&section(window.clone(), 0, width));
            assert_eq!(filled == 0, none, "{window:?}");
            assert_eq!(empty == 0, all, "{window:?}");
            shown += 1;
        }
    }
    assert!(shown > 500, "{shown}");
}

/// A window whose reset time has come draws no meter and no share. Break:
/// `<` for `<=`.
#[test]
fn an_ended_window_is_not_drawn() {
    for (after, ended) in [(59, true), (60, true), (61, false), (3_600, false)] {
        for resets in [
            Resets::At(NOW - 60 + after),
            Resets::After(after, "soon".into()),
        ] {
            let window = Window {
                name: "tokens".into(),
                used: Some(5_000),
                resets: Some(resets),
                ..Window::default()
            };
            let rows = section(window, 60, 90);
            let text = rows.join("\n");
            assert_eq!(metered(&rows) == (0, 0), ended, "{after}: {text}");
            assert_eq!(!text.contains("50%"), ended, "{after}: {text}");
            assert_eq!(text.contains("ended"), ended, "{after}: {text}");
        }
    }
}

/// A share and a meter are drawn only when the share was given, or both
/// what is left and of what. Break: a share supplied where none is.
#[test]
fn a_share_is_stated_or_absent() {
    let mut dice = Dice(0x850);
    for _ in 0..600 {
        let window = any(&mut dice);
        let known =
            window.used.is_some() || window.left.is_some_and(|(left, of)| of > 0 && left <= of);
        for width in [60, 79, 90] {
            let rows = section(window.clone(), 0, width);
            let text = rows.join("\n");
            assert_eq!(text.contains('%'), known, "{window:?}\n{text}");
            assert_eq!(metered(&rows) != (0, 0), known, "{window:?}\n{text}");
            // Under 80 columns the word `resets` goes, not the time.
            assert_eq!(
                text.contains("today "),
                window.resets.is_some(),
                "{window:?}\n{text}"
            );
        }
    }
}

/// `weekly` is the name of 10,080 minutes and of no other length. Break:
/// name the second window `weekly` whatever its length.
#[test]
fn weekly_is_only_ten_thousand_and_eighty_minutes() {
    let lengths = [
        60, 3_600, 18_000, 86_400, 604_740, 604_800, 604_860, 1_209_600,
    ];
    for length in lengths {
        let window = Window {
            name: "secondary".into(),
            length: Some(length),
            used: Some(100),
            ..Window::default()
        };
        let said = standing(&[window], NOW, NOW, 0).map(|field| field.text);
        let weekly = said
            .as_deref()
            .is_some_and(|text| text.starts_with("weekly"));
        assert_eq!(weekly, length == 604_800, "{length}: {said:?}");
    }
}

/// The status line's window is the longest stated, or a shorter one with
/// less than 20% left; it is low from 20% and out at none. Break: show the
/// one with the least left, or take 20% for a shorter one.
#[test]
fn the_status_field_is_the_longest_or_a_shorter_one_nearly_used() {
    let mut dice = Dice(0x1115);
    for _ in 0..2_000 {
        let used = |dice: &mut Dice| {
            [0, 1, 5_000, 8_000, 8_100, 9_999, 10_000, 12_000][dice.roll(8) as usize]
        };
        let (long, short) = (used(&mut dice), used(&mut dice));
        let window = |length, used| Window {
            name: "x".into(),
            length: Some(length),
            used: Some(used),
            ..Window::default()
        };
        let windows = [window(18_000, short), window(604_800, long)];
        let field = standing(&windows, NOW, NOW, 0).map(|field| (field.text, field.mood));
        let percent = |used: u32| match used {
            0 => 100,
            used if used >= 10_000 => 0,
            used => ((10_000 - used) / 100).max(1),
        };
        let shows_short = percent(short) < 20 && percent(long) > 0;
        let (name, stated) = match shows_short {
            true => ("5 hours", short),
            false => ("weekly", long),
        };
        let percent = percent(stated);
        let mood = match percent {
            0 => Mood::Out,
            1..=20 => Mood::Low,
            _ => Mood::Fine,
        };
        assert_eq!(
            field,
            Some((format!("{name} {percent}% left"), mood)),
            "{long} {short}"
        );
    }
    assert_eq!(standing(&[], NOW, NOW, 0), None);
}

/// A low or used-up share is on the status line at every width that holds
/// it. Break: drop it with the dim one.
#[test]
fn a_low_share_is_never_dropped() {
    for (mood, kept) in [(Mood::Low, true), (Mood::Out, true), (Mood::Fine, false)] {
        let text = "weekly 7% left";
        let fields = Fields {
            model: Some("gpt-6.3-astra".into()),
            effort: Some("high".into()),
            plan: true,
            ctx: Some(18),
            agents: Some(4),
            left: Some(Standing {
                text: text.into(),
                mood,
            }),
            ..Fields::default()
        };
        // The mode's name stands before it and is never dropped either.
        let least = if kept { 26 } else { 20 };
        let narrow: Vec<bool> = (least..=120)
            .map(|width| {
                status::facts(&fields, room(width, wide))
                    .text
                    .contains(text)
            })
            .collect();
        assert_eq!(
            narrow.iter().all(|shown| *shown),
            kept,
            "{mood:?}: {narrow:?}"
        );
        assert!(narrow.last().is_some_and(|shown| *shown));
    }
}

/// A used-up window names its weekday within a week, and its date from seven
/// days on. Break: always the weekday.
#[test]
fn a_far_reset_is_named_by_its_date() {
    for (days, by_weekday) in [(1, true), (6, true), (7, false), (30, false)] {
        let window = Window {
            name: "month".into(),
            used: Some(10_000),
            resets: Some(Resets::At(NOW + days * 86_400)),
            ..Window::default()
        };
        let said = standing(&[window], NOW, NOW, 0).map(|field| field.text);
        let weekdays = ["Mon ", "Tue ", "Wed ", "Thu ", "Fri ", "Sat ", "Sun "];
        let named = said
            .as_deref()
            .is_some_and(|text| weekdays.iter().any(|day| text.contains(day)));
        assert_eq!(named, by_weekday, "{days}: {said:?}");
    }
}
