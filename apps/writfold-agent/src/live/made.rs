//! How a session's thread makes its model.
use super::{Cancels, Make, Model, OpenedSession, Where};
use crate::{providers::reported::Reported, wake::Post};
use std::sync::Arc;
use writfold_harness::event::{ModelChoice, View};

/// How a session's thread makes its model.
pub(super) fn maker(
    choice: ModelChoice,
    (tape, source, reported): (crate::provider::Tape, crate::auth::Source, Reported),
    record: crate::usage::Record,
) -> Make {
    Box::new(move |sink| {
        let mut model = crate::provider::OpenAi::from_source(choice, tape, source, false)?;
        model.set_live(sink);
        model.set_record(record);
        model.set_reported(reported);
        let cancel = model.canceller();
        Ok((
            Box::new(model) as Box<dyn writfold_harness::port::Model>,
            cancel,
        ))
    })
}

type StartedSession = (Box<dyn Model>, Arc<Cancels>, OpenedSession);

/// Make the model and open the session it will answer for on the worker.
pub(super) fn start(
    at: &Where,
    make: Make,
    limit: u64,
    seen: &Post<Vec<View>>,
) -> Result<StartedSession, String> {
    let (mut model, cancel) =
        make(sink(seen)).map_err(|why| format!("cannot start the model: {why}"))?;
    let hard = model
        .choice()
        .map_or(0, |choice| crate::provider::hard_at(limit, &choice.id));
    let opened = super::open(at, &mut *model, (limit, hard)).map_err(|why| why.to_string())?;
    Ok((model, cancel, opened))
}

/// The words of a reply, painted as they arrive: views from the wire, never
/// events, never journaled.
fn sink(seen: &Post<Vec<View>>) -> crate::provider::Sink {
    let words = seen.clone();
    Arc::new(move |agent, text| {
        let text = text.to_owned();
        drop(words.send(vec![View::Delta { agent, text }]));
    })
}

pub(super) fn attach_task_sink(
    set: &crate::tools::CoreTools,
    tx: std::sync::mpsc::Sender<super::Msg>,
) {
    set.task
        .manager
        .set_sink(Arc::new(move |ev| drop(tx.send(super::Msg::Event(ev)))));
}

pub(super) fn configure_tasks(
    at: &Where,
    model: &mut dyn Model,
    driver: &mut writfold_harness::drive::Driver,
) {
    let task_cfg = match &at.settings {
        Some(loaded) => loaded.tasks(writfold_core::native::task::Sitting::Terminal),
        None => {
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
            let files = crate::roots::project_files(&at.cwd, &at.kb);
            crate::standings::tasks(
                home.as_deref(),
                &files,
                writfold_core::native::task::Sitting::Terminal,
            )
        }
    };
    if task_cfg.on {
        model.tasks_on(true);
        driver.push(writfold_harness::event::Event::Task(
            writfold_harness::event::TaskEvent::Configure(task_cfg),
        ));
    }
}

pub(super) fn work_typed(
    words: &str,
    (at, set, engine): (
        &Where,
        &crate::tools::CoreTools,
        &writfold_harness::engine::Engine,
    ),
    (driver, seen): (&mut writfold_harness::drive::Driver, &Post<Vec<View>>),
) {
    let trimmed = words.trim();
    if let Some(rest) = trimmed.strip_prefix("forget ") {
        forget_kept(rest.trim(), &at.cwd, seen);
        return;
    }
    let (clean, also_forget) = match trimmed.strip_suffix(" --forget") {
        Some(head) => (head.trim(), true),
        None => (trimmed, false),
    };
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let roots = set.run.roots.now();
    let session = crate::work::Session {
        tree: &at.cwd,
        kb: &at.kb,
        home: home.as_deref(),
        roots: &roots,
    };
    match crate::work::typed(clean, session) {
        Ok(ask) => {
            if let writfold_harness::event::WorkAsk::Drop { id } = &ask
                && let Some((path, write)) = writfold_harness::engine::kept_by_id(engine, *id)
            {
                if also_forget {
                    forget_kept_path(&path, write, &at.cwd, seen);
                } else {
                    let text = format!(
                        "{path} is kept for later sessions too · forget it from harness.toml? run `/work forget {path}`"
                    );
                    let agent = writfold_harness::id::AgentId::MAIN;
                    drop(seen.send(vec![View::Notice { agent, text }]));
                }
            }
            let (text, done) = crate::work::used(&ask, &at.cwd);
            let linked = crate::work::linked(&ask, session, engine.may_contain());
            for text in text.into_iter().chain(linked) {
                let agent = writfold_harness::id::AgentId::MAIN;
                drop(seen.send(vec![View::Notice { agent, text }]));
            }
            if !done {
                driver.push(writfold_harness::event::Event::Work(ask));
            }
        }
        Err(text) => {
            let notice = View::Notice {
                agent: writfold_harness::id::AgentId::MAIN,
                text,
            };
            drop(seen.send(vec![notice]));
        }
    }
}

fn forget_kept(path: &str, work_tree: &std::path::Path, seen: &Post<Vec<View>>) {
    let real = std::fs::canonicalize(path)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| path.to_owned());
    let tree = std::fs::canonicalize(work_tree)
        .unwrap_or_else(|_| work_tree.to_path_buf())
        .display()
        .to_string();
    let Some(dir) = crate::roots::operator_dir_here() else {
        return;
    };
    let file = dir.join(crate::roots::HARNESS_FILE);
    let res = crate::child_models::rewrite(&file, |text| {
        let after_work = crate::roots::edit::forget_folder(text, &tree, &real, true)?;
        crate::roots::edit::forget_folder(&after_work, &tree, &real, false)
    });
    let text = match res {
        Ok(()) => format!("forgot {real} for later sessions in your harness.toml"),
        Err(why) => format!("could not update harness.toml: {why}"),
    };
    let agent = writfold_harness::id::AgentId::MAIN;
    drop(seen.send(vec![View::Notice { agent, text }]));
}

fn forget_kept_path(path: &str, write: bool, work_tree: &std::path::Path, seen: &Post<Vec<View>>) {
    let tree = std::fs::canonicalize(work_tree)
        .unwrap_or_else(|_| work_tree.to_path_buf())
        .display()
        .to_string();
    let Some(dir) = crate::roots::operator_dir_here() else {
        return;
    };
    let file = dir.join(crate::roots::HARNESS_FILE);
    let res = crate::child_models::rewrite(&file, |text| {
        crate::roots::edit::forget_folder(text, &tree, path, write)
    });
    let text = match res {
        Ok(()) => format!("forgot {path} for later sessions in your harness.toml"),
        Err(why) => format!("could not update harness.toml: {why}"),
    };
    let agent = writfold_harness::id::AgentId::MAIN;
    drop(seen.send(vec![View::Notice { agent, text }]));
}

pub(super) fn handle_quiet(
    next: super::waited::Next,
    (at, set, engine, cancel, clock, ended): (
        &Where,
        &crate::tools::CoreTools,
        &writfold_harness::engine::Engine,
        &Arc<Cancels>,
        super::clock::Clock,
        Option<writfold_harness::turn::Ended>,
    ),
    (policy, file, held, driver, seen): (
        &mut crate::core_policy::CorePolicy,
        &mut crate::journal::FileJournal,
        &mut super::goal::Held,
        &mut writfold_harness::drive::Driver,
        &Post<Vec<View>>,
    ),
) -> bool {
    match next {
        super::waited::Next::Event(event) => super::hear::push(event, driver, clock),
        super::waited::Next::Report(asked) => {
            super::reports::send::answer(asked, at, policy, file);
        }
        super::waited::Next::Work(words) => work_typed(&words, (at, set, engine), (driver, seen)),
        super::waited::Next::Undo(id) => {
            let text = match set.edit.undo_change(id) {
                Ok(msg) | Err(msg) => msg,
            };
            drop(seen.send(vec![View::Notice {
                agent: writfold_harness::id::AgentId::MAIN,
                text,
            }]));
        }
        super::waited::Next::Goal(op) => held.between(op, cancel, (driver, seen)),
        super::waited::Next::Tick => {}
        super::waited::Next::Over => {
            driver.push(writfold_harness::event::Event::SessionEnd { how: ended });
            return true;
        }
    }
    false
}
