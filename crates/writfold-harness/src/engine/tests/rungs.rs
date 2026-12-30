//! A call that needs several rungs at once (#969): asked about in one box,
//! run by one yes, and never let through by an approval or a standing that
//! covers only one of them.
use super::ask::answer;
use super::batch::{started, waits};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event, Mode, Shown, View, Wanted, WorkPlace};
use crate::id::{AgentId, CallId};
use crate::site::{Site, Verdict};
use crate::standings::Reach;
use crate::standings::Standings;
use crate::tool::Kind;
use writfold_core::native::approval::Standing;
use writfold_core::native::authority::{Act, At};

const MAIN: AgentId = AgentId::MAIN;

mod exact;

fn run(subject: &str, args: &str) -> Wanted {
    Wanted {
        wants: None,
        unread: false,
        net: false,
        shows: Vec::new(),
        commit: None,
        tool: "run".into(),
        kind: Kind::Shell,
        subject: subject.into(),
        args: args.into(),
    }
}

/// The site that judged the call, and all the engine did after a pass.
fn judged(engine: &mut Engine, call: Wanted) -> (Option<Site>, Vec<Command>) {
    all_judged(engine, vec![call])
}

fn all_judged(engine: &mut Engine, calls: Vec<Wanted>) -> (Option<Site>, Vec<Command>) {
    let mut out = engine.step(Event::ModelCalls { agent: MAIN, calls });
    let mut judge = None;
    for (agent, site, consult, call) in waits(&out) {
        judge = Some(site);
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        }));
    }
    (judge, out)
}

fn asked(out: &[Command]) -> bool {
    out.iter().any(|c| matches!(c, Command::Ask { .. }))
}

/// Whether a call was dispatched.
fn dispatched(out: &[Command]) -> bool {
    (out.iter()).any(|c| matches!(c, Command::Dispatch { .. }))
}

fn refused(out: &[Command]) -> bool {
    out.iter().any(|c| matches!(c, Command::Request { .. }))
}

fn with(network: Standing, folders: Standing, publish: Standing) -> Engine {
    started().with_standings(Standings::default().says(&[
        (Reach::Network, network),
        (Reach::Folders, folders),
        (Reach::Publish, publish),
    ]))
}

/// Every order of judging a call, ending a session approval and starting the
/// call: it starts only by an approval that is still in force.
#[test]
fn a_call_that_waits_starts_only_by_an_approval_still_in_force() {
    for args in [r#"{"network":true}"#, r#"{"outside":true}"#] {
        for revoke in [false, true] {
            // Before judging, between judging and start, not at all.
            for when in [0, 1, 2] {
                let line = "gh api user";
                let mut engine = with(Standing::Ask, Standing::Ask, Standing::Ask);
                judged(&mut engine, run(line, args));
                engine.step(answer(&engine, 1, Answer::Session));
                let mut out = engine.step(Event::ToolReturned {
                    call: CallId(1),
                    outcome: super::batch::ok("done"),
                });
                super::ask::pass_all(&mut engine, &mut out);
                let approval = engine.approvals()[0].0;
                let event = || match revoke {
                    true => Event::Revoke { approval },
                    false => Event::Resumed,
                };
                if when == 0 {
                    engine.step(event());
                }
                let (_, out) = judged(&mut engine, run(line, args));
                let call = out.iter().find_map(|command| match command {
                    Command::Dispatch { permit } => Some(permit.call().clone()),
                    _ => None,
                });
                if when == 1 {
                    engine.step(event());
                }
                let started = call.map(|call| {
                    // As the driver starts one.
                    if engine.passed_by_session(&call) {
                        engine.step(Event::Starting {
                            agent: call.agent,
                            call: call.id,
                        });
                    }
                    matches!(engine.at_start(&call), crate::engine::AtStart::Start(_))
                });
                let in_force = !engine.approvals().is_empty();
                let at = format!("{args} revoke {revoke} {when}: {started:?} {out:?}");
                match started {
                    None => assert!(when == 0 && asked(&out), "{at}"),
                    Some(true) => assert!(in_force, "{at}"),
                    Some(false) => assert!(when == 1, "{at}"),
                }
            }
        }
    }
}

/// Every set of rungs under every standing of each: it runs unasked only
/// when each is held, is refused when any is off, and otherwise one yes runs
/// it.
#[test]
fn a_call_runs_unasked_only_when_all_it_reaches_for_is_held() {
    let each = [Standing::Held, Standing::Ask, Standing::Off];
    for set in 1..8_u8 {
        let has = |bit: u8| set & bit != 0;
        let mut args = Vec::new();
        if has(1) {
            args.push(r#""network":true"#);
        }
        if has(2) {
            args.push(r#""read":["/x"]"#);
        }
        let args = format!("{{{}}}", args.join(","));
        let subject = if has(4) { "git $sub" } else { "make" };
        for (network, folders, publish) in each
            .iter()
            .flat_map(|n| each.iter().map(move |f| (n, f)))
            .flat_map(|(n, f)| each.iter().map(move |p| (*n, *f, *p)))
        {
            let mut engine = with(network, folders, publish);
            let (_, out) = judged(&mut engine, run(subject, &args));
            let needs: Vec<Standing> = [(1, network), (2, folders), (4, publish)]
                .into_iter()
                .filter(|(bit, _)| has(*bit))
                .map(|(_, standing)| standing)
                .collect();
            let at = format!("{subject} {args} {network:?} {folders:?} {publish:?}");
            if needs.contains(&Standing::Off) {
                assert!(refused(&out) && !asked(&out), "{at}: {out:?}");
            } else if needs.contains(&Standing::Ask) {
                assert!(asked(&out) && !dispatched(&out), "{at}: {out:?}");
                let out = engine.step(answer(&engine, 1, Answer::Once));
                assert!(dispatched(&out), "{at}: {out:?}");
            } else {
                assert!(dispatched(&out), "{at}: {out:?}");
            }
        }
    }
}

/// An approval of a command with the network for the session does not cover
/// the same command with a folder of home beside it.
#[test]
fn a_session_approval_for_the_network_does_not_cover_a_folder_too() {
    let network = r#"{"network":true}"#;
    let both = r#"{"network":true,"read":["~/.config/gh"]}"#;
    assert!(covered("gh api user", network, "gh api user", network));
    assert!(!covered("gh api user", network, "gh api user", both));
}

/// With no sandbox a yes for the session covers the very command it was
/// given to, from the same place and with the same folders (#1351).
#[test]
fn a_session_approval_with_no_sandbox_covers_that_command_alone() {
    let outside = r#"{"outside":true}"#;
    let to = |first, second| covered(first, outside, second, outside);
    assert!(to("docker compose up", "docker compose up"));
    assert!(!to("docker compose", "docker compose up"));
    assert!(!to("git -C sub log", "git -C sub status"));
    let both = r#"{"outside":true,"read":["/x"]}"#;
    assert!(!covered("make check", outside, "make check", both));
}

/// A guarded push is asked every time, also by a command with no sandbox
/// that a yes for the session was given to; its box offers none (#1351).
#[test]
fn a_guarded_push_has_no_session_yes() {
    use crate::wants::{Want, Wants};
    let mut engine = with(Standing::Ask, Standing::Ask, Standing::Ask);
    let push = || {
        let mut call = run("git $sub origin main", r#"{"outside":true}"#);
        call.wants = Some(Ok(Box::new(Wants::must(vec![
            Want::new(Act::Run, At::Guarded, Vec::new()),
            Want::new(Act::Push, At::Guarded, Vec::new()),
        ]))));
        call
    };
    let (_, first) = judged(&mut engine, push());
    let offered = first.iter().find_map(|command| match command {
        Command::Show(View::Asked { argv, .. }) => Some(argv.clone()),
        _ => None,
    });
    assert_eq!(offered, Some(None), "{first:?}");
    engine.step(answer(&engine, 1, Answer::Session));
    assert!(engine.approvals().is_empty(), "{:?}", engine.approvals());
}

/// Whether approving the first command for the session (its first two
/// words) lets the second run with no question.
fn covered(first: &str, first_args: &str, second: &str, second_args: &str) -> bool {
    let mut engine = with(Standing::Ask, Standing::Ask, Standing::Ask);
    judged(&mut engine, run(first, first_args));
    engine.step(answer(&engine, 1, Answer::Session));
    let mut out = engine.step(Event::ToolReturned {
        call: CallId(1),
        outcome: super::batch::ok("done"),
    });
    super::ask::pass_all(&mut engine, &mut out);
    let (_, out) = judged(&mut engine, run(second, second_args));
    assert!(asked(&out) != dispatched(&out));
    !asked(&out)
}

/// The session form by words is offered for the network or no sandbox. A
/// folder beside them has its own form (#981); alone it offers no words.
#[test]
fn a_session_form_by_words_is_for_the_network_or_no_sandbox() {
    for (subject, args, offered) in [
        ("gh api user", r#"{"network":true}"#, true),
        ("gh api user", r#"{"network":true,"write":true}"#, true),
        ("make all", r#"{"outside":true}"#, true),
        ("gh api user", r#"{"network":true,"read":["/x"]}"#, true),
        ("docker compose up", r#"{"outside":true}"#, true),
        ("git $sub origin", "{}", false),
        (
            "docker compose up",
            r#"{"outside":true,"read":["/x"]}"#,
            true,
        ),
        ("make all", r#"{"read":["/x"]}"#, false),
    ] {
        let mut engine = with(Standing::Ask, Standing::Ask, Standing::Ask);
        let (_, out) = judged(&mut engine, run(subject, args));
        let form = out.iter().find_map(|c| match c {
            Command::Show(View::Asked { argv, .. }) => Some(argv.is_some()),
            _ => None,
        });
        assert_eq!(form, Some(offered), "{subject} {args}");
    }
}

/// A push without the sandbox is still judged where a publish is.
#[test]
fn a_push_outside_the_sandbox_is_judged_at_publish() {
    let mut engine = with(Standing::Ask, Standing::Ask, Standing::Ask);
    let (site, out) = judged(&mut engine, run("git $sub", r#"{"outside":true}"#));
    assert_eq!(site, Some(Site::Publish));
    assert!(asked(&out));
}

/// Words approved for the network beside a folder cover no folder.
#[test]
fn words_approved_beside_a_folder_leave_the_folder_asked() {
    let both = r#"{"network":true,"read":["/x"]}"#;
    assert!(!covered("gh api user", both, "gh api repos", both));
    assert!(covered(
        "gh api user",
        both,
        "gh api repos",
        r#"{"network":true}"#
    ));
}

/// Confirm asks before a command that may write, and not before one that
/// cannot (#971).
#[test]
fn confirm_asks_only_for_a_command_that_may_write() {
    for (args, asks) in [("{}", false), (r#"{"write":true}"#, true)] {
        let mut engine = with(Standing::Ask, Standing::Ask, Standing::Ask);
        engine.step(Event::Mode(Mode::Confirm));
        let (_, out) = judged(&mut engine, run("git status", args));
        assert_eq!(asked(&out), asks, "{args}");
        assert_eq!(dispatched(&out), !asks, "{args}");
    }
}

/// Approve `gh api user` with the network for the session.
fn approved(folders: Standing) -> Engine {
    let mut engine = with(Standing::Ask, folders, Standing::Ask);
    judged(&mut engine, run("gh api user", r#"{"network":true}"#));
    engine.step(answer(&engine, 1, Answer::Session));
    let mut out = engine.step(Event::ToolReturned {
        call: CallId(1),
        outcome: super::batch::ok("done"),
    });
    super::ask::pass_all(&mut engine, &mut out);
    engine
}

/// An approval of the network answers the network, not a sign-in folder
/// the same words also read, whatever a file holds of folders.
#[test]
fn a_network_approval_does_not_answer_a_sign_in_folder() {
    let mut engine = approved(Standing::Held);
    let mut call = run("gh api user", r#"{"network":true,"read":["~/.ssh"]}"#);
    call.shows = vec![Shown {
        path: "/h/.ssh".into(),
        write: false,
        signin: true,
        place: WorkPlace {
            holds_home: false,
            holds_tree: false,
            sign_in: true,
            tool_root: false,
            reserved: false,
            unlooked: false,
        },
        repos: 0,
        own: false,
    }];
    let (_, out) = judged(&mut engine, call);
    assert!(asked(&out) && !dispatched(&out), "{out:?}");
}

/// A rule's ask is not answered by an approval of the command's words.
#[test]
fn a_network_approval_does_not_answer_a_rule_that_asks() {
    let mut engine = approved(Standing::Ask);
    let call = run("gh api user", r#"{"network":true}"#);
    let mut out = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![call],
    });
    let mut rule = Verdict::deny("a rule asks", "");
    rule.decision = writfold_core::guard::Decision::Ask.into();
    rule.fix = None;
    for (agent, site, consult, call) in waits(&out) {
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: rule.clone(),
        }));
    }
    assert!(asked(&out) && !dispatched(&out), "{out:?}");
}

/// The driver itself: a call that waits behind a revoke does not start,
/// whether the approval passed it or its own box left that approval.
#[test]
fn the_driver_applies_a_revoke_before_it_starts_a_waiting_call() {
    for by_its_own_box in [true, false] {
        let mut engine = with(Standing::Ask, Standing::Ask, Standing::Ask);
        let args = r#"{"outside":true}"#;
        judged(&mut engine, run("gh api user", args));
        let mut out = engine.step(answer(&engine, 1, Answer::Session));
        if !by_its_own_box {
            out = engine.step(Event::ToolReturned {
                call: CallId(1),
                outcome: super::batch::ok("done"),
            });
            super::ask::pass_all(&mut engine, &mut out);
            out = judged(&mut engine, run("gh api user", args)).1;
        }
        super::ask::pass_all(&mut engine, &mut out);
        let mut driver = crate::drive::Driver::default();
        for command in out {
            if matches!(command, Command::Dispatch { .. }) {
                driver.given(command);
            }
        }
        driver.ahead(Event::Revoke {
            approval: engine.approvals()[0].0,
        });
        let mut model = crate::mock::ScriptedModel::default();
        let mut policy = crate::mock::MockPolicy::default();
        let tools = crate::mock::demo::tools();
        let mut ports = crate::drive::Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: None,
        };
        let shown = driver.settle(&mut engine, &mut ports, 100);
        let told = format!("{shown:?} {:?}", model.seen);
        // #1429: instead of failing with "ask for it again", the call asks.
        let asked_again = shown.iter().any(|v| matches!(v, View::Asked { .. }));
        assert!(
            asked_again && !told.contains("no tool named"),
            "{by_its_own_box}: {told}"
        );
    }
}
