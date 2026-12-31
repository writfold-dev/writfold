//! `/mode` and the box of open (#1297, #1298): the two ways, beside
//! Shift+Tab and the start flags, by which the operator switches. Only they
//! make these events.
mod goals;

use super::{Command, Live, Present, Scene, Step, answer_event, send};
use writfold_harness::event::{Event, Mode, mode_within};
use writfold_harness_view::{decide::Reply, open_box::Opened};

/// The operator's `/mode` or an answer of the box.
pub(super) fn step(step: Step, present: &mut Present, to: (&mut Scene, &Live)) {
    match step {
        Step::Slash(Command::Mode(wanted)) => command(wanted, present, to),
        Step::Opened(choice) => opened(choice, present, to),
        Step::Slash(Command::Goal(rest)) => goals::typed(&rest, present, to),
        Step::Goal(approved) => goals::answered(approved, present, to.1),
        _ => {}
    }
}

/// `/mode NAME`, or `/mode` for the screen.
fn command(wanted: Option<Mode>, present: &mut Present, (scene, live): (&mut Scene, &Live)) {
    let ceiling = scene.mode_ceiling();
    match wanted {
        // The screen (#1435): the engine says what each mode asks.
        None => {
            present.ask_modes();
            send(live, Event::ShowModes);
        }
        // Not yet allowed here: the box says what it means first.
        Some(Mode::Open)
            if !scene.open_in_cycle()
                && scene.mode_in_force() != Mode::Open
                && mode_within(Mode::Open, ceiling) =>
        {
            present.show_open_box(scene.open_kept());
        }
        Some(mode) => send(live, Event::Mode(mode)),
    }
}

/// The box was answered.
fn opened(choice: Opened, present: &mut Present, (scene, live): (&mut Scene, &Live)) {
    use writfold_core::native::mode::{self, OpenAnswer};
    present.close_open_box();
    let answer = match choice {
        Opened::No => return scene.note("open stays off"),
        Opened::Session => OpenAnswer::Session,
        Opened::Keep => OpenAnswer::Keep,
    };
    let keep = if mode::keeps(answer) {
        match keep_in_cycle() {
            Ok(()) => true,
            Err(why) => {
                scene.note(&format!("kept for this session only: {why}"));
                false
            }
        }
    } else {
        false
    };
    send(live, Event::AllowOpen { keep });
    send(live, Event::Mode(Mode::Open));
}

/// The operator's answers to the box. A yes that keeps a site (#1339), a model
/// (#1010), or folders for later sessions in this tree (#1314) also writes
/// into their own `harness.toml`; the engine holds it for this session whether
/// or not that worked.
pub(super) fn answered(
    replies: Vec<Reply>,
    (scene, live): (&mut Scene, &Live),
    work_tree: &std::path::Path,
) {
    for reply in replies {
        let ask = scene.asks.iter().find(|ask| ask.request == reply.request);
        let site = ask
            .and_then(|ask| ask.site())
            .filter(|_| reply.folders)
            .map(str::to_owned);
        let model = ask
            .and_then(|ask| ask.model())
            .filter(|_| reply.folders)
            .map(str::to_owned);
        let send_provider = ask
            .and_then(|ask| ask.send_provider())
            .filter(|_| reply.folders)
            .map(|sp| (sp.id.clone(), sp.name.clone()));
        let kept_folders: Vec<(String, bool)> = if reply.keep_folders && reply.folders {
            ask.map(|a| {
                a.detail
                    .offered
                    .iter()
                    .map(|p| (p.clone(), false))
                    .chain(a.detail.work.iter().map(|p| (p.clone(), true)))
                    .collect()
            })
            .unwrap_or_default()
        } else {
            Vec::new()
        };
        if let Some(model) = model {
            let written = rewrite(|text| crate::roots::edit::allow(text, &model, true));
            scene.note(&match written {
                Ok(()) => format!("{model} is written into your harness.toml"),
                Err(why) => format!("{model} is kept for this session only: {why}"),
            });
        }
        if let Some(site) = site {
            let written = rewrite(|text| crate::roots::edit::keep_web(text, &site));
            scene.note(&match written {
                Ok(()) => format!("{site} is written into your harness.toml"),
                Err(why) => format!("{site} is kept for this session only: {why}"),
            });
        }
        if let Some((prov_id, prov_name)) = send_provider {
            keep_send_provider(scene, work_tree, &prov_id, &prov_name);
        }
        if !kept_folders.is_empty() {
            keep_answered_folders(scene, work_tree, &kept_folders);
        }
        send(live, answer_event(reply));
    }
}

/// Write `send:<provider>` under `[[hold]] in = "<tree>"` in the operator's
/// `harness.toml` (#1124, #1125).
pub(super) fn keep_send_provider(
    scene: &mut Scene,
    work_tree: &std::path::Path,
    provider_id: &str,
    provider_name: &str,
) {
    let tree = std::fs::canonicalize(work_tree)
        .unwrap_or_else(|_| work_tree.to_path_buf())
        .display()
        .to_string();
    let written = rewrite(|text| crate::roots::edit::keep_send(text, &tree, provider_id));
    scene.note(&match written {
        Ok(()) => format!("sending this project to {provider_name} is kept in your harness.toml"),
        Err(why) => format!("sending to {provider_name} is kept for this session only: {why}"),
    });
}

fn keep_answered_folders(
    scene: &mut Scene,
    work_tree: &std::path::Path,
    folders: &[(String, bool)],
) {
    let tree = std::fs::canonicalize(work_tree)
        .unwrap_or_else(|_| work_tree.to_path_buf())
        .display()
        .to_string();
    for (path, write) in folders {
        let written = rewrite(|text| crate::roots::edit::keep_folder(text, &tree, path, *write));
        scene.note(&match written {
            Ok(()) => format!("{path} is kept in your harness.toml for sessions started here"),
            Err(why) => format!("{path} is kept for this session only: {why}"),
        });
    }
}

/// Write it into the operator's own file.
fn keep_in_cycle() -> Result<(), String> {
    rewrite(crate::roots::edit::keep_open)
}

fn rewrite(change: impl FnOnce(&str) -> Result<String, String>) -> Result<(), String> {
    let dir = crate::roots::operator_dir_here().ok_or("there is no home folder")?;
    let file = dir.join(crate::roots::HARNESS_FILE);
    crate::child_models::rewrite(&file, change)
}
