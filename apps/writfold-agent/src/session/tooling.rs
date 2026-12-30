//! The tools of a session, and its work folders (#1293) as they are told
//! when it opens.
use super::{Where, report_tool, tool_roots, web_tool};
use crate::{core_policy::CorePolicy, tools};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use writfold_harness::{
    drive::Driver,
    engine::Engine,
    event::{Event, WorkBy},
};

fn session_task_hours(at: &Where) -> u64 {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let files = [
        at.cwd.join(".writfold/harness.toml"),
        at.kb.join(".writfold/harness.toml"),
    ];
    crate::standings::tasks(
        home.as_deref(),
        &files,
        writfold_core::native::task::Sitting::Terminal,
    )
    .hours
}

fn make_retained(at: &Where, policy: &mut CorePolicy) -> tools::Retained {
    let mut retained = (policy.ws.repo.as_ref())
        .map(|repo| tools::Retained::in_git_dir(&repo.git_dir, &policy.session))
        .unwrap_or_default();
    retained.tasks_hours = session_task_hours(at);
    policy.tasks_mgr = retained.tasks.clone();
    retained
}

pub(crate) fn tool_set(at: &Where, policy: &mut CorePolicy) -> tools::CoreTools {
    let stops: Arc<tools::run::stops::Stops> = Arc::default();
    let roots = policy.roots.clone();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    roots.open(tool_roots(at), home, &at.cwd);
    let (kb, delivering) = outside_tree(at, policy, (&roots, &stops));
    let retained = make_retained(at, policy);
    let (trees, work, tasks_mgr) = (
        policy.trees.clone(),
        crate::work::Folders::default(),
        retained.tasks.clone(),
    );
    tools::CoreTools {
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
            kb: at.kb.clone(),
            trees: trees.clone(),
            work: work.clone(),
            seen: policy.seen.clone(),
            retained: retained.clone(),
            pins: tools::Pins::default(),
        },
        edit: tools::Edit {
            work: work.clone(),
            kb: at.kb.clone(),
            tree: at.cwd.clone(),
            trees: trees.clone(),
            seen: policy.seen.clone(),
        },
        search: tools::Search {
            work: work.clone(),
            tree: at.cwd.clone(),
            trees: trees.clone(),
            stops: stops.clone(),
        },
        run: tools::Run {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            kb: at.kb.clone(),
            work: work.clone(),
            seen: policy.seen.clone(),
            retained,
            stops,
            known: Default::default(),
            roots: roots.clone(),
            session: policy.session.clone(),
        }
        .remember(),
        task: tools::tasks::TaskTool { manager: tasks_mgr },
        skill: tools::Skill {
            skills: crate::skills::Skills::open(&at.kb, &at.cwd),
            kb: kb.clone(),
        },
        report: report_tool(at, policy),
        deliver: tools::Deliver(delivering.clone()),
        publish: tools::Publish(delivering),
        commit: tools::Commit {
            work: work.clone(),
            ..tools::Commit::new(at.cwd.clone(), at.kb.clone(), trees.clone())
        },
        worktree: tools::Worktree {
            work: work.clone(),
            roots,
            ..tools::Worktree::new(at.cwd.clone(), at.kb.clone(), trees.clone())
        },
        kb,
    }
}

/// The `kb` tool, and what a delivery and a publish are made with.
fn outside_tree(
    at: &Where,
    policy: &CorePolicy,
    (roots, stops): (&crate::roots::Shared, &Arc<tools::run::stops::Stops>),
) -> (tools::Kb, tools::Delivering) {
    let kb = tools::Kb {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
        trees: policy.trees.clone(),
        roots: roots.clone(),
        stops: stops.clone(),
        names: policy.names.clone(),
    };
    let delivering = tools::Delivering {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
        clock: at.clock,
        servers: crate::standings::servers(std::env::var_os("HOME").map(PathBuf::from).as_deref()),
        limits: crate::mcp::Limits::default(),
    };
    (kb, delivering)
}

/// The folders `--work` named, as asks of the engine.
pub(super) fn flagged(driver: &mut Driver, at: &Where, set: &tools::CoreTools) -> io::Result<()> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    for named in &at.work {
        let roots = set.run.roots.now();
        let session = crate::work::Session {
            tree: &at.cwd,
            kb: &at.kb,
            home: home.as_deref(),
            roots: &roots,
        };
        let ask = crate::work::added(named, WorkBy::Flag, session);
        driver.push(Event::Work(ask.map_err(io::Error::other)?));
    }
    Ok(())
}

/// Give a resumed session's work folders to the tools again, and drop the
/// ones that no longer lead where they did.
pub(crate) fn resume_work(
    engine: &Engine,
    driver: &mut Driver,
    set: &tools::CoreTools,
    at: &Where,
) {
    let folders = engine.work_folders();
    writfold_harness::port::Tools::work(set, &folders);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let roots = set.run.roots.now();
    let session = crate::work::Session {
        tree: &at.cwd,
        kb: &at.kb,
        home: home.as_deref(),
        roots: &roots,
    };
    for ask in crate::work::gone(&folders, session) {
        driver.push(Event::Work(ask));
    }
}

#[cfg(test)]
mod tests;
