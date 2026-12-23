//! The tools a session is given, built over its policy.
use super::{Where, report_tool, tool_roots, web_tool};
use crate::{core_policy::CorePolicy, tools};
use std::path::PathBuf;
use std::sync::Arc;

pub(crate) fn tool_set(at: &Where, policy: &CorePolicy) -> tools::CoreTools {
    let stops: Arc<tools::run::stops::Stops> = Arc::default();
    let roots = policy.roots.clone();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    roots.open(tool_roots(at), home, &at.cwd);
    let kb = tools::Kb {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
        trees: policy.trees.clone(),
        roots: roots.clone(),
        approvals: Default::default(),
        stops: stops.clone(),
    };
    let delivering = tools::Delivering {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
        clock: at.clock,
        servers: crate::standings::servers(std::env::var_os("HOME").map(PathBuf::from).as_deref()),
        limits: crate::mcp::Limits::default(),
    };
    let retained = (policy.ws.repo.as_ref())
        .map(|repo| tools::Retained::in_git_dir(&repo.git_dir, &policy.session))
        .unwrap_or_default();
    let trees = policy.trees.clone();
    let (run, tasks) = runners(at, policy, (&roots, &stops, retained.clone()));
    tools::CoreTools {
        tasks,
        web: tools::Web {
            stops: stops.clone(),
            ..web_tool(at, policy)
        },
        adopt: tools::Adopt {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            seen: policy.seen.clone(),
        },
        trees: trees.clone(),
        read: tools::Read {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            seen: policy.seen.clone(),
            retained,
            pins: tools::Pins::default(),
        },
        edit: tools::Edit {
            kb: at.kb.clone(),
            tree: at.cwd.clone(),
            trees: trees.clone(),
            seen: policy.seen.clone(),
        },
        search: tools::Search {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            stops,
        },
        run,
        skill: tools::Skill {
            skills: crate::skills::Skills::open(&at.kb, &at.cwd),
            kb: kb.clone(),
        },
        report: report_tool(at, policy),
        deliver: tools::Deliver(delivering.clone()),
        publish: tools::Publish(delivering),
        kb,
    }
}

/// `run`, and the host of the tasks it leaves running (#989): the same
/// tree, roots and stop flags.
fn runners(
    at: &Where,
    policy: &CorePolicy,
    (roots, stops, retained): (
        &crate::roots::Shared,
        &Arc<tools::run::stops::Stops>,
        tools::Retained,
    ),
) -> (tools::Run, Arc<tools::run::tasks::Host>) {
    let trees = policy.trees.clone();
    let place = tools::run::tasks::Place {
        tree: at.cwd.clone(),
        trees: trees.clone(),
        kb: at.kb.clone(),
        roots: roots.clone(),
        session: policy.session.clone(),
        held: tools::SESSION_GRANTS,
        stops: stops.clone(),
    };
    let tasks = tools::run::tasks::Host::new(place, tools::run::tasks::LASTING);
    let run = tools::Run {
        tree: at.cwd.clone(),
        trees,
        kb: at.kb.clone(),
        held: tools::SESSION_GRANTS,
        seen: policy.seen.clone(),
        retained,
        stops: stops.clone(),
        known: Default::default(),
        roots: roots.clone(),
        approvals: Default::default(),
        session: policy.session.clone(),
    };
    (run, Arc::new(tasks))
}
