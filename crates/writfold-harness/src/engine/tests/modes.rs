//! Auto and confirm (#550), seen through the engine: what a call needs of
//! the operator before it runs. Auto raises a request only for what the
//! standings ask and for `outside`; confirm also asks before a change; a
//! rule's deny is never a request in either mode; with no operator a
//! question is a refusal.
use super::batch::{started, waits};
use super::children::pass;
use crate::engine::Engine;
use crate::engine::Permit;
use crate::event::Answer;
use crate::event::{Command, Event, Mode, Released, View, Wanted};
use crate::id::AgentId;
use crate::id::RequestId;
use crate::site::Verdict;
use crate::standings::Reach;
use crate::standings::Standings;
use crate::standings::Words;
use crate::tool::Allowed;
use crate::tool::Kind;
use crate::tool::{Dropped, Kept};
use crate::wants::{Act, At, Want, Wants};
use writfold_core::guard::Decision;
use writfold_core::native::approval::Standing;

/// A child's model (#975).
#[path = "models.rs"]
mod models;

const MAIN: AgentId = AgentId::MAIN;

fn wanted(tool: &str, kind: Kind, subject: &str, args: &str) -> Wanted {
    Wanted {
        wants: None,
        net: false,
        shows: Vec::new(),
        commit: None,
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: args.into(),
    }
}

fn read() -> Wanted {
    wanted("read", Kind::Read, "src/lib.rs", "")
}

fn edit() -> Wanted {
    wanted("edit", Kind::Write, "src/lib.rs", "{}")
}

fn contained() -> Wanted {
    wanted("run", Kind::Shell, "cargo test", "{}")
}

fn outside() -> Wanted {
    wanted(
        "run",
        Kind::Shell,
        "rm -r build",
        r#"{"outside":true,"why":"x"}"#,
    )
}

fn network() -> Wanted {
    wanted(
        "run",
        Kind::Shell,
        "curl x.dev",
        r#"{"network":true,"why":"x"}"#,
    )
}

/// What the engine did when the site passed (or answered `verdict`) for one call.
fn judged(engine: &mut Engine, call: Wanted, verdict: Verdict) -> Vec<Command> {
    let out = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![call],
    });
    let mut all = Vec::new();
    for (agent, site, consult, call) in waits(&out) {
        all.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: verdict.clone(),
        }));
    }
    all
}

fn asked(out: &[Command]) -> bool {
    out.iter().any(|c| matches!(c, Command::Ask { .. }))
}

fn ran(out: &[Command]) -> bool {
    out.iter().any(|c| matches!(c, Command::Dispatch { .. }))
}

fn refusal(out: &[Command]) -> Option<String> {
    out.iter().find_map(|c| match c {
        Command::Request { released, .. } => released.iter().find_map(|r| match r {
            Released::Refusal { reason, fix, .. } => {
                Some(format!("{reason} / {}", fix.clone().unwrap_or_default()))
            }
            _ => None,
        }),
        _ => None,
    })
}

fn asking() -> Engine {
    started().with_standings(Standings::default().says(&[
        (Reach::Network, Standing::Ask),
        (Reach::Folders, Standing::Ask),
    ]))
}

#[test]
fn auto_runs_what_is_held_and_raises_no_request() {
    for call in [read(), edit(), contained()] {
        let mut engine = asking();
        let out = judged(&mut engine, call, Verdict::pass());
        assert!(ran(&out) && !asked(&out), "{out:?}");
        assert!(engine.waiting().is_empty());
    }
}

#[test]
fn auto_stops_at_outside_and_at_what_the_standings_ask() {
    for call in [outside(), network()] {
        let mut engine = asking();
        let out = judged(&mut engine, call, Verdict::pass());
        assert!(asked(&out) && !ran(&out), "{out:?}");
        assert_eq!(engine.waiting().len(), 1);
    }
}

#[test]
fn a_standing_held_by_the_operator_lets_the_network_run_but_never_outside() {
    let mut engine = started().with_standings(Standings::default().says(&[
        (Reach::Network, Standing::Held),
        (Reach::Outside, Standing::Held),
    ]));
    let out = judged(&mut engine, network(), Verdict::pass());
    assert!(ran(&out) && !asked(&out), "{out:?}");
    let mut engine =
        started().with_standings(Standings::default().says(&[(Reach::Outside, Standing::Held)]));
    let out = judged(&mut engine, outside(), Verdict::pass());
    assert!(asked(&out), "outside is never held: {out:?}");
}

#[test]
fn with_no_operator_outside_is_refused_and_asks_nothing() {
    let (engine, _) = Engine::new();
    let mut engine = engine.without_operator();
    let opening = super::must(super::prompted(&mut engine), "judged");
    engine.step(pass(MAIN, crate::site::Site::PromptSubmit, opening, None));
    let out = judged(&mut engine, outside(), Verdict::pass());
    assert!(!asked(&out) && !ran(&out));
    let why = refusal(&out).unwrap_or_default();
    assert!(
        why.contains("there is no operator") && why.contains("none without an operator"),
        "{why}"
    );
}

#[test]
fn a_standing_that_is_off_refuses_without_a_question() {
    let mut engine =
        started().with_standings(Standings::default().says(&[(Reach::Network, Standing::Off)]));
    let out = judged(&mut engine, network(), Verdict::pass());
    assert!(!asked(&out) && !ran(&out));
    assert!(refusal(&out).unwrap_or_default().contains("turns off"));
}

#[test]
fn a_rule_that_denies_is_never_a_request_in_either_mode() {
    for mode in [Mode::Auto, Mode::Confirm] {
        for call in [edit(), outside(), network()] {
            let mut engine = asking();
            engine.step(Event::Mode(mode));
            let deny = Verdict::deny("rule no-push denies it", "choose another call");
            let out = judged(&mut engine, call, deny);
            assert!(!asked(&out) && !ran(&out), "{mode:?}: {out:?}");
            assert!(engine.waiting().is_empty());
            assert!(refusal(&out).unwrap_or_default().contains("rule no-push"));
        }
    }
}

#[test]
fn confirm_asks_before_a_change_and_auto_does_not() {
    let mut engine = asking();
    let out = engine.step(Event::Mode(Mode::Confirm));
    assert!(
        out.iter()
            .any(|c| matches!(c, Command::Show(View::Mode(shown)) if shown.mode == Mode::Confirm))
    );
    assert_eq!(engine.mode(), Mode::Confirm);
    let out = judged(&mut engine, edit(), Verdict::pass());
    assert!(asked(&out) && !ran(&out), "{out:?}");
    // Reading still needs nothing.
    let mut engine = asking();
    engine.step(Event::Mode(Mode::Confirm));
    let out = judged(&mut engine, read(), Verdict::pass());
    assert!(ran(&out) && !asked(&out));
    // And back to auto.
    let mut engine = asking();
    engine.step(Event::Mode(Mode::Confirm));
    engine.step(Event::Mode(Mode::Auto));
    let out = judged(&mut engine, edit(), Verdict::pass());
    assert!(ran(&out) && !asked(&out));
}

#[test]
fn a_command_a_project_says_never_runs_outside_is_refused_not_asked() {
    let mut engine = started().with_standings(Standings {
        never_outside: vec![vec!["rm".into()]],
        ..Standings::default()
    });
    let out = judged(&mut engine, outside(), Verdict::pass());
    assert!(!asked(&out) && !ran(&out));
    assert!(
        refusal(&out)
            .unwrap_or_default()
            .contains("never runs outside")
    );
    let ok = judged(&mut engine, contained(), Verdict::pass());
    assert!(
        ran(&ok),
        "contained, the same command is not covered: {ok:?}"
    );
}

#[test]
fn a_site_that_asks_still_asks_and_a_pass_is_not_softened_into_one() {
    let mut engine = asking();
    let ask = Verdict {
        decision: Decision::Ask,
        ..Verdict::pass()
    };
    let out = judged(&mut engine, read(), ask);
    assert!(asked(&out), "an owed step still asks: {out:?}");
}

#[test]
fn the_mode_survives_the_hosts_standings_after_a_replay() {
    let (mut engine, _) = Engine::new();
    engine.step(Event::Mode(Mode::Confirm));
    let engine = engine.with_standings(Standings::default());
    assert_eq!(engine.mode(), Mode::Confirm);
}

/// An engine in open, as the operator's yes leaves it.
fn opened(standings: Standings) -> Engine {
    let mut engine = started().with_standings(standings);
    engine.step(Event::AllowOpen { keep: false });
    engine.step(Event::Mode(Mode::Open));
    assert_eq!(engine.mode(), Mode::Open);
    engine
}

#[test]
fn open_is_reached_only_after_the_operator_allowed_it() {
    let mut engine = asking();
    engine.step(Event::Mode(Mode::Open));
    assert_eq!(engine.mode(), Mode::Auto);
    engine.step(Event::AllowOpen { keep: false });
    assert!(engine.mode_shown().cycle);
    engine.step(Event::Mode(Mode::Open));
    assert_eq!(engine.mode(), Mode::Open);
}

#[test]
fn open_asks_nothing_and_still_holds_denies_off_and_never() {
    let held = Standings {
        never_outside: vec![vec!["rm".into()]],
        ..Standings::default().says(&[
            (Reach::Network, Standing::Ask),
            (Reach::Outside, Standing::Ask),
        ])
    };
    for call in [edit(), contained(), network()] {
        let mut engine = opened(held.clone());
        let out = judged(&mut engine, call, Verdict::pass());
        assert!(ran(&out) && !asked(&out), "{out:?}");
    }
    let mut engine = opened(held.clone());
    let deny = Verdict::deny("rule no-push denies it", "choose another call");
    let out = judged(&mut engine, edit(), deny);
    assert!(!asked(&out) && !ran(&out), "{out:?}");
    // In open a command that asks for nothing runs uncontained, unless a
    // `never` covers it: then it runs contained, and says so (#1371).
    let mut plain = wanted("run", Kind::Shell, "rm -r build", "{}");
    plain.wants = Some(Ok(Box::new(Wants {
        must: vec![Want::new(Act::Run, At::Tree, Vec::new())],
        would: vec![Want::new(Act::Run, At::Guarded, Vec::new())],
    })));
    let mut engine = opened(held);
    let out = judged(&mut engine, plain, Verdict::pass());
    assert!(!asked(&out) && ran(&out), "{out:?}");
    let kept = out.iter().any(|command| {
        matches!(command, Command::Dispatch { permit }
            if matches!(permit.allowed().dropped.first(), Some(Dropped { why: Kept::Never(_), .. })))
    });
    assert!(kept, "{out:?}");
    let mut engine = opened(Standings::default().says(&[(Reach::Network, Standing::Off)]));
    let out = judged(&mut engine, network(), Verdict::pass());
    assert!(!asked(&out) && !ran(&out), "{out:?}");
}

/// A command with no sandbox to drop, as its tool says it.
fn removes() -> Wanted {
    let mut plain = wanted("run", Kind::Shell, "rm -r build", "{}");
    plain.wants = Some(Ok(Box::new(Wants {
        must: vec![Want::new(Act::Run, At::Tree, Vec::new())],
        would: vec![Want::new(Act::Run, At::Guarded, Vec::new())],
    })));
    plain
}

fn permit(out: &[Command]) -> Option<&Permit> {
    out.iter().find_map(|command| match command {
        Command::Dispatch { permit } => Some(permit),
        _ => None,
    })
}

#[test]
fn outside_off_alone_keeps_a_command_in_open_in_the_sandbox() {
    let free = |standings| {
        let out = judged(&mut opened(standings), removes(), Verdict::pass());
        permit(&out).map(|permit| (permit.allowed().free(), permit.allowed().dropped.clone()))
    };
    let silent = Standings {
        operator: Words::default(),
        ..Standings::default()
    };
    assert!(free(silent.clone()).is_some_and(|(free, dropped)| free && dropped.is_empty()));
    let off = silent.says(&[(Reach::Outside, Standing::Off)]);
    let (free, dropped) = free(off).unwrap_or_default();
    assert!(!free, "{dropped:?}");
    assert!(
        matches!(
            dropped.first(),
            Some(Dropped {
                why: Kept::Off { .. },
                ..
            })
        ),
        "{dropped:?}"
    );
}

/// Judged in open and left before it starts, a command does not run free on
/// the mark: whether a rule's question held it up, or a queue.
#[test]
fn leaving_open_before_a_command_starts_takes_its_free_run() {
    let left = |dispatched: Option<&Allowed>| {
        let why = dispatched.and_then(|allowed| {
            assert!(!allowed.free(), "{allowed:?}");
            allowed.dropped.first().map(|dropped| dropped.why.clone())
        });
        assert_eq!(why, Some(Kept::LeftOpen), "{dispatched:?}");
    };
    // A rule asks, the operator leaves open, then says yes.
    let mut engine = opened(Standings::default());
    let mut ask = Verdict::deny("rule asks", "choose another call");
    ask.decision = Decision::Ask;
    ask.fix = None;
    let out = judged(&mut engine, removes(), ask);
    assert!(asked(&out), "{out:?}");
    engine.step(Event::Mode(Mode::Confirm));
    let digest = out.iter().find_map(|command| match command {
        Command::Show(View::Asked { detail, .. }) => Some(detail.digest.clone()),
        _ => None,
    });
    let out = engine.step(Event::OperatorAnswer {
        request: RequestId(1),
        answer: Answer::Once,
        words: 0,
        said: None,
        folders: false,
        digest: digest.unwrap_or_default(),
    });
    left(permit(&out).map(Permit::allowed));
    // Dispatched in open, left while it waits to start.
    let mut engine = opened(Standings::default());
    let out = judged(&mut engine, removes(), Verdict::pass());
    assert!(permit(&out).is_some_and(|permit| permit.allowed().free()));
    engine.step(Event::Mode(Mode::Confirm));
    let now = permit(&out).and_then(|p| engine.at_start(p.call(), p.allowed()).ok());
    left(now.as_ref());
}

#[test]
fn a_switch_answers_no_waiting_request() {
    let mut engine = asking();
    let out = judged(&mut engine, network(), Verdict::pass());
    assert!(asked(&out));
    engine.step(Event::AllowOpen { keep: false });
    let out = engine.step(Event::Mode(Mode::Open));
    assert!(!ran(&out), "{out:?}");
    assert_eq!(engine.waiting().len(), 1);
}
