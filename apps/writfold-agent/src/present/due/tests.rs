//! No frame comes before the time the loop sleeps until. The clock goes on
//! by a millisecond at a time and nothing else happens: what is painted
//! earlier would have waited for the longest sleep.
use super::super::{
    load_tests::{SIZE, Table, table},
    *,
};
use writfold_harness::{
    event::View,
    id::{AgentId, CallId, RequestId},
};
use writfold_harness_view::status::{Copying, Picked};

const MAIN: AgentId = AgentId::MAIN;

/// How long each state is followed.
const FOLLOWED: u64 = 3_500;

fn began() -> [View; 2] {
    [
        View::AgentAdded {
            agent: MAIN,
            parent: None,
            name: "main".into(),
        },
        View::Prompt {
            agent: MAIN,
            text: "look".into(),
            places: Vec::new(),
            blocks: Vec::new(),
        },
    ]
}

fn runs() -> View {
    View::CallStarted {
        agent: MAIN,
        call: CallId(7),
        tool: "run".into(),
        subject: "sleep 9".into(),
    }
}

fn asks() -> View {
    View::Asked {
        request: RequestId(1),
        agent: MAIN,
        call: CallId(8),
        place: 0,
        tool: "run".into(),
        subject: "rm -rf build".into(),
        argv: None,
        question: None,
        detail: Box::default(),
    }
}

/// The times of the frames after `from`, when the loop sleeps until what
/// [`Present::due`] says and nothing comes. An error is a frame before that.
fn frames(table: &mut Table, from: u64) -> io::Result<Vec<u64>> {
    let mut painted = Vec::new();
    let (mut was, mut due) = (from, Some(from));
    for now in from..from.saturating_add(FOLLOWED) {
        let Table {
            present,
            screen,
            scene,
            ..
        } = table;
        present.follow_turn(scene, (std::mem::replace(&mut was, now), now));
        let came = present.paint(now, screen, scene, SIZE)?.is_some();
        if came && due.is_none_or(|due| now < due) {
            return Err(io::Error::other(format!("{now}, and {due:?} was due")));
        }
        if came {
            painted.push(now);
        }
        due = present.due(now, scene);
    }
    Ok(painted)
}

fn heard(views: &[View]) -> io::Result<Table> {
    let mut table = table("")?;
    for view in views {
        table.scene.apply(view);
    }
    table.present.clock.mark(Cause::Stream);
    Ok(table)
}

#[test]
fn a_session_at_rest_asks_for_no_time() -> io::Result<()> {
    let mut table = table("")?;
    table.present.clock.mark(Cause::Stream);
    let painted = frames(&mut table, 100)?;
    assert!(painted.len() <= 2, "{painted:?}");
    assert_eq!(table.present.due(9_000, &table.scene), None);
    Ok(())
}

#[test]
fn a_running_turn_is_drawn_at_each_beat() -> io::Result<()> {
    let painted = frames(&mut heard(&began())?, 100)?;
    assert!((25..=60).contains(&painted.len()), "{painted:?}");
    Ok(())
}

/// The working line is not drawn beside a box: a running call's seconds are,
/// from the third on.
#[test]
fn a_call_that_runs_beside_a_box_is_drawn_each_second() -> io::Result<()> {
    let [added, prompt] = began();
    let painted = frames(&mut heard(&[added, prompt, runs(), asks()])?, 100)?;
    let late = painted.iter().filter(|at| **at > 2_000).count();
    assert_eq!(late, 1, "{painted:?}");
    Ok(())
}

/// So is how long a child has been at work.
#[test]
fn a_child_that_runs_beside_a_box_is_drawn_each_second() -> io::Result<()> {
    let [added, prompt] = began();
    let child = View::AgentAdded {
        agent: AgentId(1),
        parent: Some(MAIN),
        name: "child".into(),
    };
    let painted = frames(&mut heard(&[added, prompt, child, asks()])?, 100)?;
    let late = painted.iter().filter(|at| **at > 1_500).count();
    assert_eq!(late, 2, "{painted:?}");
    Ok(())
}

/// The box says by itself, once, that it has the keyboard.
#[test]
fn a_box_that_got_the_keyboard_says_so_and_then_rests() -> io::Result<()> {
    let [added, prompt] = began();
    let mut table = heard(&[added, prompt, asks()])?;
    let painted = frames(&mut table, 100)?;
    assert!((2..=6).contains(&painted.len()), "{painted:?}");
    assert!(painted.last().is_some_and(|at| *at > 1_000), "{painted:?}");
    assert_eq!(table.present.due(4_000, &table.scene), None);
    Ok(())
}

#[test]
fn a_prompt_that_nobody_took_is_shown_after_a_moment() -> io::Result<()> {
    let mut table = table("")?;
    table.paint(100)?;
    table.present.sent.told("look here", 100);
    let painted = frames(&mut table, 101)?;
    assert_eq!(painted.len(), 1, "{painted:?}");
    Ok(())
}

/// The pager is painted at most each [`PAGER_MS`]; the last change comes.
#[test]
fn a_change_under_the_pager_comes_when_its_last_frame_is_old_enough() -> io::Result<()> {
    let mut table = heard(&began())?;
    table.present.pager = Some(Pager::default());
    let painted = frames(&mut table, 100)?;
    let apart = |two: &[u64]| match two {
        [one, other] => other.saturating_sub(*one) >= PAGER_MS,
        _ => true,
    };
    assert!(painted.len() > 5, "{painted:?}");
    assert!(painted.windows(2).all(apart), "{painted:?}");
    Ok(())
}

/// The word that something was copied goes by itself.
#[test]
fn a_word_that_goes_by_itself_has_a_time() -> io::Result<()> {
    let mut table = table("")?;
    table.paint(100)?;
    assert_eq!(table.present.due(100, &table.scene), None);
    let word = Copying::Sent(Picked::of("one"));
    table.present.hand.said = Some((std::time::Instant::now(), word));
    let due = table.present.due(100, &table.scene);
    assert!(
        due.is_some_and(|at| (2_000..=3_100).contains(&at)),
        "{due:?}"
    );
    Ok(())
}
