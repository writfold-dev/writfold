//! The `commit` tool in the engine (#853): the proved kernel's answer, the
//! approval of one commit or of a branch, and the hand-typed commit.
use super::batch::{ok, started, waits, want};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event, PlannedCommit, View, Wanted};
use crate::id::{AgentId, RequestId};
use crate::site::{Site, Verdict};
use crate::standings::Reach;
use crate::standings::Standings;
use crate::tool::Kind;
use writfold_core::native::{approval::Standing, commit::Place};

const MAIN: AgentId = AgentId::MAIN;

fn plan(branch: &str) -> PlannedCommit {
    PlannedCommit {
        folder: None,
        branch: Some(branch.into()),
        fresh: None,
        parent: Some("4f2a91c0".into()),
        places: vec![Place::Inside],
        files: vec![("a".into(), "+1 -0".into())],
        hooks: Vec::new(),
        barred: None,
        made: None,
        push: None,
        forward: None,
        proposal: None,
    }
}

fn commit(message: &str, plan: PlannedCommit) -> Wanted {
    let mut wanted = want("commit", Kind::Commit, message);
    wanted.args = format!("{{\"message\":{message:?}}}");
    wanted.commit = Some(Box::new(plan));
    wanted
}

fn engine(declared: Standing) -> Engine {
    started().with_standings(Standings::default().says(&[(Reach::Commit, declared)]))
}

/// No file says a word of commits: the mode's own question.
fn unsaid() -> Engine {
    started().with_standings(super::kept::nothing_said())
}

/// Ask for `wanted` and pass its site with `verdict`.
fn judged(engine: &mut Engine, wanted: Wanted, verdict: Verdict) -> Vec<Command> {
    let all = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![wanted],
    });
    let (agent, site, consult, call) = waits(&all)[0];
    assert_eq!(site, Site::Publish);
    engine.step(Event::Verdict {
        agent,
        site,
        consult,
        call,
        verdict,
    })
}

fn asked(commands: &[Command]) -> Option<(RequestId, crate::detail::Detail)> {
    commands.iter().find_map(|command| match command {
        Command::Show(View::Asked {
            request, detail, ..
        }) => Some((*request, (**detail).clone())),
        _ => None,
    })
}

fn dispatched(commands: &[Command]) -> bool {
    (commands.iter()).any(|command| matches!(command, Command::Dispatch { .. }))
}

fn said(commands: &[Command]) -> String {
    format!("{commands:?}")
}

fn answer(engine: &mut Engine, asked: &[Command], answer: Answer) -> Vec<Command> {
    let (request, detail) = self::asked(asked).unwrap_or_default_request();
    engine.step(Event::OperatorAnswer {
        request,
        answer,
        words: 0,
        said: None,
        folders: false,
        digest: detail.digest,
    })
}

/// A missing box answers no request, so the assertion after it fails.
trait OrNoRequest {
    fn unwrap_or_default_request(self) -> (RequestId, crate::detail::Detail);
}

impl OrNoRequest for Option<(RequestId, crate::detail::Detail)> {
    fn unwrap_or_default_request(self) -> (RequestId, crate::detail::Detail) {
        self.unwrap_or((RequestId(0), crate::detail::Detail::default()))
    }
}

/// The dispatched call returns and is recorded, so that the next one can
/// be asked for.
fn finish(engine: &mut Engine, commands: &[Command]) {
    let Some(call) = commands.iter().find_map(|command| match command {
        Command::Dispatch { permit } => Some(permit.call().id),
        _ => None,
    }) else {
        return;
    };
    let back = engine.step(Event::ToolReturned {
        call,
        outcome: ok("done"),
    });
    for (agent, site, consult, call) in waits(&back) {
        engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        });
    }
}

#[test]
fn a_commit_asks_with_its_message_files_and_parent_and_runs_on_yes() {
    let mut engine = unsaid();
    let shown = judged(
        &mut engine,
        commit("one\ntwo", plan("fix/x")),
        Verdict::pass(),
    );
    let (_, detail) = asked(&shown).unwrap_or_default_request();
    assert_eq!(detail.does, "make one local commit on fix/x");
    assert_eq!(detail.change, ["two"]);
    let facts = detail.commit.clone().unwrap_or_default();
    assert_eq!(facts.branch.as_deref(), Some("fix/x"));
    assert_eq!(
        facts.rows,
        [
            ("files", "a +1 -0".to_owned()),
            ("parent", "4f2a91c".to_owned())
        ]
    );
    assert!(!dispatched(&shown));
    assert!(dispatched(&answer(&mut engine, &shown, Answer::Once)));
}

#[test]
fn a_session_answer_holds_commits_on_that_branch_and_no_other() {
    let mut engine = unsaid();
    let shown = judged(&mut engine, commit("one", plan("fix/x")), Verdict::pass());
    let ran = answer(&mut engine, &shown, Answer::Session);
    assert!(dispatched(&ran));
    finish(&mut engine, &ran);
    let same = judged(&mut engine, commit("two", plan("fix/x")), Verdict::pass());
    assert!(dispatched(&same) && asked(&same).is_none(), "{same:?}");
    finish(&mut engine, &same);
    let other = judged(&mut engine, commit("three", plan("main")), Verdict::pass());
    assert!(asked(&other).is_some() && !dispatched(&other), "{other:?}");
}

#[test]
fn a_session_answer_never_answers_a_rule_that_asks() {
    let mut engine = unsaid();
    let shown = judged(&mut engine, commit("one", plan("fix/x")), Verdict::pass());
    let ran = answer(&mut engine, &shown, Answer::Session);
    finish(&mut engine, &ran);
    let mut rule = Verdict::deny("a rule asks", "");
    rule.decision = writfold_core::guard::Decision::Ask.into();
    let next = judged(&mut engine, commit("two", plan("fix/x")), rule);
    assert!(asked(&next).is_some() && !dispatched(&next), "{next:?}");
}

#[test]
fn an_answer_names_the_message_the_branch_and_the_parent() {
    let digest = |message: &str, plan: PlannedCommit| {
        let mut engine = engine(Standing::Ask);
        let shown = judged(&mut engine, commit(message, plan), Verdict::pass());
        asked(&shown).unwrap_or_default_request().1.digest
    };
    let base = digest("one", plan("fix/x"));
    assert_eq!(base, digest("one", plan("fix/x")));
    assert_ne!(base, digest("two", plan("fix/x")));
    assert_ne!(base, digest("one", plan("fix/y")));
    let moved = PlannedCommit {
        parent: Some("aaaa".into()),
        ..plan("fix/x")
    };
    assert_ne!(base, digest("one", moved));
}

#[test]
fn the_standing_holds_or_turns_commits_off_and_confirm_mode_asks() {
    let mut held = engine(Standing::Held);
    let shown = judged(&mut held, commit("one", plan("x")), Verdict::pass());
    assert!(dispatched(&shown) && asked(&shown).is_none(), "{shown:?}");
    let mut confirm = engine(Standing::Held);
    confirm.step(Event::Mode(writfold_core::native::approval::Mode::Confirm));
    let shown = judged(&mut confirm, commit("one", plan("x")), Verdict::pass());
    assert!(asked(&shown).is_some() && !dispatched(&shown), "{shown:?}");
    let mut off = engine(Standing::Off);
    let shown = judged(&mut off, commit("one", plan("x")), Verdict::pass());
    assert!(asked(&shown).is_none() && !dispatched(&shown));
    assert!(said(&shown).contains("turns off"), "{shown:?}");
}

#[test]
fn what_the_host_bars_or_the_kernel_refuses_raises_no_box() {
    let barred = PlannedCommit {
        barred: Some("`gpg.program` runs `x`".into()),
        ..plan("x")
    };
    let reserved = PlannedCommit {
        places: vec![Place::Reserved],
        ..plan("x")
    };
    for (planned, words) in [(barred, "gpg.program"), (reserved, "never commits")] {
        let mut engine = engine(Standing::Held);
        let shown = judged(&mut engine, commit("one", planned), Verdict::pass());
        assert!(asked(&shown).is_none() && !dispatched(&shown), "{words}");
        assert!(said(&shown).contains(words), "{shown:?}");
    }
}

#[test]
fn a_commit_or_add_typed_into_run_is_refused_before_any_box() {
    for command in [
        "git commit -m done",
        "git add -A",
        "cd sub && git -C x commit --amend",
    ] {
        let mut engine = engine(Standing::Held);
        let all = engine.step(Event::ModelCalls {
            agent: MAIN,
            calls: vec![want("run", Kind::Shell, command)],
        });
        let (agent, site, consult, call) = waits(&all)[0];
        let out = engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        });
        assert!(asked(&out).is_none() && !dispatched(&out), "{command}");
        assert!(
            said(&out).contains("use the commit tool"),
            "{command}: {out:?}"
        );
    }
}

#[test]
fn in_open_a_commit_typed_into_run_runs() {
    let mut engine = engine(Standing::Held);
    engine.step(Event::AllowOpen { keep: false });
    engine.step(Event::Mode(writfold_core::native::approval::Mode::Open));
    let out = judged(
        &mut engine,
        want("run", Kind::Shell, "git commit -m done"),
        Verdict::pass(),
    );
    assert!(dispatched(&out), "{out:?}");
}

#[test]
fn only_a_literal_commit_or_add_counts_as_by_hand() {
    assert!(crate::standings::commits_by_hand("git -C x commit -m y"));
    for command in ["git status", "echo git commit", "git $sub", "git push"] {
        assert!(!crate::standings::commits_by_hand(command), "{command}");
    }
}
