//! `/approvals` and the owed kind of request, seen through the engine.
use super::ask::{answer, asked_shell, asking};
use super::batch::{started, waits, want};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event, View};
use crate::id::{AgentId, CallId};
use crate::site::Verdict;
use crate::tool::Kind;

mod folders;

const MAIN: AgentId = AgentId::MAIN;

fn notices(out: &[Command]) -> Vec<String> {
    out.iter()
        .filter_map(|command| match command {
            Command::Show(View::Notice { text, .. }) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// `/approvals`: what is in force and what was given once, each with the
/// digest of the call the box showed; and a revoke says what it did.
#[test]
fn the_approvals_are_listed_with_their_digests_and_a_revoke_says_what_it_did() {
    let mut engine = started();
    assert_eq!(
        notices(&engine.step(Event::ListApprovals)),
        ["no approvals this session"]
    );
    asked_shell(&mut engine, &["git push origin main"]);
    engine.step(answer(&engine, 1, Answer::Session));
    let listed = notices(&engine.step(Event::ListApprovals)).join("\n");
    assert!(listed.contains("git push"), "{listed}");
    assert!(
        listed.contains("session") && listed.contains("no sandbox"),
        "{listed}"
    );
    let digest = engine.digest.of(&crate::tool::Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(1),
        agent: MAIN,
        tool: "shell".into(),
        kind: Kind::Shell,
        subject: "git push origin main".into(),
        args: r#"{"outside":true,"why":"test"}"#.into(),
    });
    assert!(listed.contains(&digest), "{listed} lacks {digest}");
    let id = engine.approvals()[0].0;
    let out = engine.step(Event::Revoke { approval: id });
    assert_eq!(
        notices(&out),
        [format!("approval {id} revoked: its command asks again")]
    );
    assert!(engine.approvals().is_empty());
    let again = notices(&engine.step(Event::Revoke { approval: id }));
    assert_eq!(again, [format!("no approval {id}")]);
}

/// An approval given once is on the record and cannot be revoked: it is spent.
#[test]
fn an_approval_given_once_is_listed_and_is_not_revocable() {
    let mut engine = started();
    asked_shell(&mut engine, &["make deploy"]);
    engine.step(answer(&engine, 1, Answer::Once));
    let listed = notices(&engine.step(Event::ListApprovals)).join("\n");
    assert!(
        listed.contains("once") && listed.contains("make deploy"),
        "{listed}"
    );
    assert!(engine.approvals().is_empty(), "once is not in force");
    let id = 1;
    let said = notices(&engine.step(Event::Revoke { approval: id }));
    assert!(said[0].contains("spent"), "{said:?}");
}

/// The main agent asks for a command and the site itself says `ask`.
fn owed_shell(engine: &mut Engine, command: &str) -> Vec<Command> {
    let all = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![want("shell", Kind::Shell, command)],
    });
    let mut out = Vec::new();
    for (agent, site, consult, call) in waits(&all) {
        out.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict {
                reason: "a gate is owed".into(),
                fix: Some("run `writfold kb gate run unit`".into()),
                ..asking()
            },
        }));
    }
    out
}

/// A request the site raised is of kind `owed`: it shows what is owed, has
/// no session form, and no session approval of anything else passes it.
#[test]
fn an_owed_step_is_a_request_of_its_own_kind_with_no_session_form() {
    let mut engine = started();
    asked_shell(&mut engine, &["git push origin main"]);
    engine.step(answer(&engine, 1, Answer::Session));
    assert_eq!(engine.approvals().len(), 1, "a session approval is held");
    let back = engine.step(Event::ToolReturned {
        call: CallId(1),
        outcome: super::batch::ok("pushed"),
    });
    for (agent, site, consult, call) in waits(&back) {
        engine.step(super::children::pass(agent, site, consult, call));
    }
    // The same command, now owed: the approval does not cover it.
    let out = owed_shell(&mut engine, "git push origin main");
    let asked: Vec<_> = out
        .iter()
        .filter_map(|command| match command {
            Command::Show(View::Asked { detail, argv, .. }) => Some((detail.clone(), argv.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 1, "the owed step asks: {out:?}");
    let (detail, argv) = &asked[0];
    let (reason, fix) = detail.owed.clone().unwrap_or_default();
    assert_eq!(reason, "a gate is owed");
    assert_eq!(fix.as_deref(), Some("run `writfold kb gate run unit`"));
    assert_eq!(*argv, None, "no session answer is offered");
    // A session answer is once, and records nothing.
    let id = engine.waiting()[0].0;
    engine.step(answer(&engine, id, Answer::Session));
    assert_eq!(
        engine.approvals().len(),
        1,
        "an owed step adds no session approval"
    );
}

/// An answered box leaves its answer with the closing of the request, and
/// no row that names a call by number (#985).
#[test]
fn an_answered_request_closes_with_the_answer_and_no_waiting_row() {
    let mut engine = started();
    let raised = asked_shell(&mut engine, &["make deploy"]);
    let out = engine.step(answer(&engine, 1, Answer::Refuse));
    let said = notices(&raised).into_iter().chain(notices(&out));
    assert!(said.into_iter().all(|row| !row.contains("waits for")));
    let answered = out.iter().any(|command| {
        matches!(
            command,
            Command::Show(View::Closed {
                answer: Some((Answer::Refuse, None)),
                ..
            })
        )
    });
    assert!(answered, "{out:?}");
}

/// The operator's no to an `outside` call that named folders says which
/// smaller rung to ask for (#1295).
#[test]
fn a_refused_outside_call_that_named_folders_names_the_smaller_rung() {
    let mut engine = started();
    let mut wanted = want("shell", Kind::Shell, "ls /opt/sdk");
    wanted.args = r#"{"outside":true,"read":["/opt/sdk"],"why":"x"}"#.into();
    let all = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![wanted],
    });
    for (agent, site, consult, call) in waits(&all) {
        engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        });
    }
    let out = engine.step(answer(&engine, 1, Answer::Refuse));
    let fixes: Vec<&str> = (out.iter())
        .filter_map(|command| match command {
            Command::Show(View::Refused { fix, .. }) => fix.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(
        fixes,
        [r#"ask again without "outside", with "read": ["/opt/sdk"]"#]
    );
}
