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
    if let Some(loaded) = &at.settings {
        return loaded
            .tasks(writfold_core::native::task::Sitting::Terminal)
            .hours;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let files = crate::roots::project_files(&at.cwd, &at.kb);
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

fn host_git_tools(
    at: &Where,
    policy: &CorePolicy,
    trees: &crate::trees::Trees,
    work: &crate::work::Folders,
    roots: crate::roots::Shared,
    proposals: crate::compose::proposal::ProposalStore,
    undo: crate::tools::edit::undo::UndoStore,
) -> (
    tools::Commit,
    tools::Worktree,
    tools::Push,
    tools::Forward,
    tools::Merge,
) {
    (
        tools::Commit {
            work: work.clone(),
            provenance: Some(tools::ProvenanceContext {
                session: policy.session.clone(),
                seen: policy.seen.clone(),
                names: policy.names.clone(),
            }),
            ..tools::Commit::new(at.cwd.clone(), at.kb.clone(), trees.clone())
        },
        tools::Worktree {
            work: work.clone(),
            roots,
            ..tools::Worktree::new(at.cwd.clone(), at.kb.clone(), trees.clone())
        },
        tools::Push {
            work: work.clone(),
            ..tools::Push::new(at.cwd.clone(), trees.clone())
        },
        tools::Forward {
            work: work.clone(),
            ..tools::Forward::new(at.cwd.clone(), trees.clone())
        },
        tools::Merge {
            work: work.clone(),
            proposals,
            undo,
            ..tools::Merge::new(at.cwd.clone(), trees.clone(), policy.seen.clone())
        },
    )
}

fn session_undo(policy: &CorePolicy) -> crate::tools::edit::undo::UndoStore {
    policy
        .ws
        .repo
        .as_ref()
        .map_or_else(crate::tools::edit::undo::UndoStore::default, |repo| {
            crate::tools::edit::undo::UndoStore::in_git_dir(&repo.git_dir, &policy.session)
        })
}

fn session_pictures(policy: &CorePolicy) -> crate::pictures::Pictures {
    policy
        .ws
        .repo
        .as_ref()
        .map_or_else(crate::pictures::Pictures::default, |repo| {
            crate::pictures::Pictures::in_dir(crate::pictures::dir(&repo.git_dir, &policy.session))
        })
}

fn make_read_edit_run(
    at: &Where,
    policy: &CorePolicy,
    trees: &crate::trees::Trees,
    work: &crate::work::Folders,
    retained: tools::Retained,
    undo: crate::tools::edit::undo::UndoStore,
    (roots, stops): (crate::roots::Shared, Arc<tools::run::stops::Stops>),
) -> (tools::Read, tools::Edit, tools::Search, tools::Run) {
    let read = tools::Read {
        tree: at.cwd.clone(),
        kb: at.kb.clone(),
        trees: trees.clone(),
        work: work.clone(),
        seen: policy.seen.clone(),
        retained: retained.clone(),
        pins: tools::Pins::default(),
        pictures: session_pictures(policy),
    };
    let edit = tools::Edit {
        work: work.clone(),
        kb: at.kb.clone(),
        tree: at.cwd.clone(),
        trees: trees.clone(),
        seen: policy.seen.clone(),
        undo,
    };
    let search = tools::Search {
        work: work.clone(),
        tree: at.cwd.clone(),
        trees: trees.clone(),
        stops: stops.clone(),
    };
    let run = tools::Run {
        tree: at.cwd.clone(),
        trees: trees.clone(),
        kb: at.kb.clone(),
        work: work.clone(),
        seen: policy.seen.clone(),
        retained,
        stops,
        known: Default::default(),
        roots,
        session: policy.session.clone(),
    }
    .remember();
    (read, edit, search, run)
}

pub(crate) fn tool_set(at: &Where, policy: &mut CorePolicy) -> tools::CoreTools {
    let stops: Arc<tools::run::stops::Stops> = Arc::default();
    let roots = policy.roots.clone();
    roots.open(
        tool_roots(at),
        std::env::var_os("HOME").map(PathBuf::from),
        &at.cwd,
    );
    let (kb, delivering) = outside_tree(at, policy, (&roots, &stops));
    let retained = make_retained(at, policy);
    let (trees, work, tasks_mgr, proposals, undo) = (
        policy.trees.clone(),
        crate::work::Folders::default(),
        retained.tasks.clone(),
        retained.proposals.clone(),
        session_undo(policy),
    );
    let (commit, worktree, push, forward, merge) = host_git_tools(
        at,
        policy,
        &trees,
        &work,
        roots.clone(),
        proposals.clone(),
        undo.clone(),
    );
    let (read, edit, search, run) = make_read_edit_run(
        at,
        policy,
        &trees,
        &work,
        retained,
        undo,
        (roots, stops.clone()),
    );
    tools::CoreTools {
        web: tools::Web {
            stops,
            ..web_tool(at, policy)
        },
        adopt: tools::Adopt {
            tree: at.cwd.clone(),
            trees: trees.clone(),
            seen: policy.seen.clone(),
        },
        trees,
        read,
        edit,
        search,
        run,
        task: tools::tasks::TaskTool { manager: tasks_mgr },
        skill: tools::Skill {
            skills: crate::skills::Skills::open(&at.kb, &at.cwd),
            kb: kb.clone(),
        },
        report: report_tool(at, policy),
        compose: crate::compose::host::ComposeTool { proposals },
        deliver: tools::Deliver(delivering.clone()),
        publish: tools::Publish(delivering),
        commit,
        worktree,
        push,
        forward,
        merge,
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
    let servers = match &at.settings {
        Some(loaded) => loaded.servers(),
        None => crate::standings::servers(std::env::var_os("HOME").map(PathBuf::from).as_deref()),
    };
    let delivering = tools::Delivering {
        kb: at.kb.clone(),
        cwd: at.cwd.clone(),
        session: policy.session.clone(),
        clock: at.clock,
        servers,
        limits: crate::mcp::Limits::default(),
    };
    (kb, delivering)
}

/// The folders `--work` named and kept folders from earlier sessions (#1314),
/// as asks of the engine.
pub(super) fn flagged(
    driver: &mut Driver,
    at: &Where,
    set: &tools::CoreTools,
    no_operator: bool,
) -> io::Result<()> {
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
    if !no_operator && !at.no_kept {
        load_kept(driver, at, set, home.as_deref())?;
    }
    Ok(())
}

/// Load kept folders (`[[hold]]` with `in = "<tree>"` and `read:`/`work:`)
/// active in this tree, dropping and naming any that no longer lead where
/// they did or are no longer keepable (#1314).
fn load_kept(
    driver: &mut Driver,
    at: &Where,
    set: &tools::CoreTools,
    home: Option<&std::path::Path>,
) -> io::Result<()> {
    let settings = at.settings()?;
    if settings.standings.rules.kept.is_empty() {
        return Ok(());
    }
    let session_tree = std::fs::canonicalize(&at.cwd)
        .unwrap_or_else(|_| at.cwd.clone())
        .display()
        .to_string();
    let roots = set.run.roots.now();
    let session = crate::work::Session {
        tree: &at.cwd,
        kb: &at.kb,
        home,
        roots: &roots,
    };
    let mut active = 0_usize;
    for entry in &settings.standings.rules.kept {
        let target = std::path::Path::new(&entry.path);
        let same = std::fs::canonicalize(target).is_ok_and(|real| real == target && real.is_dir());
        let mut place = crate::work::place(target, session);
        if entry.write && writfold_core::native::approval::keepable(place, true) && same {
            place.unlooked = crate::tools::run::repositories(target, &at.kb).cut;
        }
        if !same || !writfold_core::native::approval::keepable(place, entry.write) {
            let text = format!(
                "kept folder {} no longer leads where it did or may not be kept; dropped",
                entry.path
            );
            driver.push(Event::Settled { text });
            continue;
        }
        driver.push(Event::Work(writfold_harness::event::WorkAsk::Kept {
            tree: entry.tree.clone(),
            session_tree: session_tree.clone(),
            path: entry.path.clone(),
            place,
            write: entry.write,
        }));
        active = active.saturating_add(1);
    }
    if active > 0 {
        let noun = if active == 1 { "folder" } else { "folders" };
        let text = format!("{active} {noun} kept from earlier sessions · /work lists them");
        driver.push(Event::Settled { text });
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
    writfold_harness::port::Tools::shown(set, &engine.kept_folders());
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
