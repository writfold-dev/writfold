//! The laws of the Limits section (#881), over made-up windows. Each names
//! the deliberate break that must fail it.
use super::{Dice, room, texts, wide};
use crate::{
    scene::Scene,
    usage::{About, SignIn, Tab, body},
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
            (Some(used), _) => (used == 0, used >= 10_000),
            (None, Some((left, of))) if of > 0 => (left >= of, left == 0),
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
        for width in [44, 79, 90] {
            let rows = section(window.clone(), 0, width);
            let text = rows.join("\n");
            assert_eq!(text.contains('%'), known, "{window:?}\n{text}");
            assert_eq!(metered(&rows) != (0, 0), known, "{window:?}\n{text}");
            assert_eq!(
                text.contains("resets"),
                window.resets.is_some(),
                "{window:?}\n{text}"
            );
        }
    }
}
