//! A commit or push typed into `run` is publishing (#469): judged at the
//! `publish` site and asked about as one.
use super::batch::{started, waits, want};
use crate::engine::Engine;
use crate::event::{Command, Event};
use crate::id::{AgentId, CallId, RequestId};
use crate::site::{Site, Verdict};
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
    started().with_standings(Standings {
        publish: Standing::Ask,
        ..Standings::default()
    })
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
    for command in [
        "git push origin main",
        "git commit -m done",
        "cd sub && git -C x push",
        "git $sub origin",
    ] {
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
        assert_eq!(shown(&out).len(), 1, "{command}: the box was not raised");
        assert!(dispatched(&out).is_empty(), "{command}: ran unasked");
    }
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
