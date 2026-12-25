//! What a mode held without asking (#1297): counted per mode and right for
//! `/approvals`, and no part of any decision.
use super::kept::nothing_said;
use super::modes::{contained, edit, judged, network, permit, ran, read};
use super::{batch::ok, batch::started};
use crate::engine::Engine;
use crate::event::{Command, Event, Mode, View, Wanted};
use crate::site::Verdict;
use crate::standings::Reach;
use writfold_core::native::approval::Standing;

/// Run `call` to its end and say what its permit held so.
fn through(engine: &mut Engine, call: Wanted) -> Vec<(Mode, Reach)> {
    let out = judged(engine, call, Verdict::pass());
    let held = permit(&out).map(|permit| (permit.call().id, permit.allowed().unasked.clone()));
    let Some((id, held)) = held else {
        return Vec::new();
    };
    let mut after = engine.step(Event::ToolReturned {
        call: id,
        outcome: ok("done"),
    });
    super::ask::pass_all(engine, &mut after);
    held
}

fn shown(engine: &mut Engine) -> String {
    let out = engine.step(Event::ListApprovals);
    let text = out.iter().find_map(|command| match command {
        Command::Show(View::Notice { text, .. }) => Some(text.clone()),
        _ => None,
    });
    text.unwrap_or_default()
}

#[test]
fn what_a_mode_held_is_counted_by_mode_and_right() {
    let mut engine = started().with_standings(nothing_said());
    assert_eq!(shown(&mut engine), "no approvals this session");
    assert_eq!(through(&mut engine, read()), []);
    assert_eq!(through(&mut engine, contained()), []);
    let change = [(Mode::Auto, Reach::Change)];
    assert_eq!(through(&mut engine, edit()), change);
    assert_eq!(through(&mut engine, edit()), change);
    engine.step(Event::Mode(Mode::Flow));
    assert_eq!(through(&mut engine, edit()), [(Mode::Flow, Reach::Change)]);
    let counted = "no approvals this session\n\
                   not asked, counted a call\n\
                   held by auto: change 2\n\
                   held by flow: change 1";
    assert_eq!(shown(&mut engine), counted);
}

#[test]
fn what_a_file_holds_or_the_operator_allows_is_not_the_modes() {
    let held = nothing_said().says(&[(Reach::Network, Standing::Held)]);
    let mut engine = started().with_standings(held);
    let out = judged(&mut engine, network(), Verdict::pass());
    assert!(ran(&out), "{out:?}");
    assert_eq!(
        permit(&out).map(|permit| permit.allowed().unasked.clone()),
        Some(Vec::new())
    );
}

#[test]
fn open_counts_what_it_held_and_raises_nothing() {
    let mut engine = super::modes::opened(nothing_said());
    let held = through(&mut engine, network());
    assert!(held.contains(&(Mode::Open, Reach::Network)), "{held:?}");
    assert!(engine.waiting().is_empty());
    let text = shown(&mut engine);
    assert!(text.contains("held by open: network 1"), "{text}");
}
