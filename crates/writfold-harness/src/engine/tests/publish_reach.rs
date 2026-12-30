//! A commit or push typed into `run` is publishing (#469): judged at the
//! `publish` site and asked about as one.
use super::batch::{started, waits, want};
use crate::engine::Engine;
use crate::event::{Command, Event};
use crate::id::{AgentId, CallId, RequestId};
use crate::site::{Site, Verdict};
use crate::standings::Reach;
use crate::tool::Kind;

const MAIN: AgentId = AgentId::MAIN;

fn shown(commands: &[Command]) -> Vec<(RequestId, u64)> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Ask { request, call, .. } => Some((*request, call.id.0)),
            _ => None,
        })
        .collect()
}

fn dispatched(commands: &[Command]) -> Vec<CallId> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Dispatch { permit } => Some(permit.call().id),
            _ => None,
        })
        .collect()
}

/// A main agent under the app's standings: publishing asks.
fn publishing_engine() -> Engine {
    use crate::standings::Standings;
    use writfold_core::native::approval::Standing;
    started().with_standings(Standings::default().says(&[(Reach::Publish, Standing::Ask)]))
}

/// The site each shell command is first judged at.
fn judged_at(engine: &mut Engine, command: &str) -> Vec<Site> {
    let all = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![want("run", Kind::Shell, command)],
    });
    waits(&all).iter().map(|(_, site, ..)| *site).collect()
}

#[test]
fn a_commit_or_push_typed_into_run_is_judged_at_publish_and_asks_the_operator() {
    // Plain `git push` is judged at Publish and then refused before any box
    // naming the dedicated `push` tool (#858).
    for command in ["git push origin main", "cd sub && git -C x push"] {
        let mut engine = publishing_engine();
        let all = engine.step(Event::ModelCalls {
            agent: MAIN,
            calls: vec![want("run", Kind::Shell, command)],
        });
        let (agent, site, consult, call) = waits(&all)[0];
        assert_eq!(site, Site::Publish, "{command}");
        let out = engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        });
        assert!(shown(&out).is_empty(), "{command}: refused before box");
        assert!(dispatched(&out).is_empty(), "{command}: ran unasked");
        assert!(format!("{out:?}").contains("use the push tool"), "{out:?}");
    }
    // Dynamic git subcommand is judged at Publish and asks the operator.
    let mut engine = publishing_engine();
    let all = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![want("run", Kind::Shell, "git $sub origin")],
    });
    let (agent, site, consult, call) = waits(&all)[0];
    assert_eq!(site, Site::Publish);
    let out = engine.step(Event::Verdict {
        agent,
        site,
        consult,
        call,
        verdict: Verdict::pass(),
    });
    assert_eq!(shown(&out).len(), 1, "the box was not raised");
    assert!(dispatched(&out).is_empty(), "ran unasked");
}

#[test]
fn an_ordinary_command_is_still_judged_at_pre_tool_and_runs_unasked() {
    let mut engine = publishing_engine();
    for command in ["cargo test", "echo git push", "git status", "git log -1"] {
        assert_eq!(
            judged_at(&mut engine, command),
            [Site::PreTool],
            "{command}"
        );
        engine.step(Event::Interrupt { agent: MAIN });
        engine = publishing_engine();
    }
}

#[test]
fn the_box_for_an_mcp_publish_names_the_server_and_says_it_runs_outside() {
    use crate::detail;
    use crate::standings::{Server, Standings};
    let standings = Standings {
        servers: vec![Server {
            name: "slack".into(),
            command: vec!["slack-mcp".into(), "--stdio".into()],
        }],
        ..Standings::default()
    };
    let call = |route: &str| crate::tool::Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(1),
        agent: MAIN,
        tool: "publish".into(),
        kind: Kind::Publish,
        subject: "cand".into(),
        args: route.into(),
    };
    let mut named = detail::of(
        &call("mcp__slack__post"),
        String::new(),
        &crate::engine::tests::declared::of(&call("mcp__slack__post")).must,
    );
    detail::publishing(&mut named, &call("mcp__slack__post"), &standings);
    assert!(named.rung.contains("outside the sandbox"), "{named:?}");
    assert!(
        named.adds.contains("`slack-mcp --stdio`") && named.adds.contains("as you"),
        "{named:?}"
    );
    let mut unknown = detail::of(
        &call("mcp__other__post"),
        String::new(),
        &crate::engine::tests::declared::of(&call("mcp__other__post")).must,
    );
    detail::publishing(&mut unknown, &call("mcp__other__post"), &standings);
    assert!(
        unknown.adds.contains("is not in your harness file"),
        "{unknown:?}"
    );
    let mut plain = detail::of(
        &call("sh post.sh"),
        String::new(),
        &crate::engine::tests::declared::of(&call("sh post.sh")).must,
    );
    detail::publishing(&mut plain, &call("sh post.sh"), &standings);
    assert_eq!(plain.rung, "publishing");
}
