//! `writfold kb flow <subcommand>` (#721, #1883, #1884, #1885, #1889):
//! - `show [ID] [--check FILE]` — generated text of declared flows
//! - `status [--session ID]` — active flow pipeline or `flow: none`
//! - `enter ID [--session ID] [--actor operator|model]` — enter a flow
//! - `leave [--session ID] [--actor operator|model]` — leave a flow (operator only)
//! - `similar STATEMENT [--session ID]` — check and record similar places
//! - `account [--session ID]` — ~10-line end-of-run account
//! - `seal GATE [--run ID] [--held-out] [--check FILE]... [--caught N --planted M]`
//! - `check` — check `applies_to` guideline coverage against `no_guideline_for`
use super::{flow_text, followed};
use crate::gate::seal::{self, SealSpec};
use crate::workspace::discover;
use std::path::PathBuf;
pub use writfold_core::followed::Actor;
use writfold_core::followed::Entry;

/// Which `kb flow` action to execute.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    Show,
    Status,
    Enter {
        flow_id: String,
        actor: Actor,
    },
    Leave {
        actor: Actor,
    },
    Similar {
        statement: String,
    },
    Account,
    Seal {
        gate: String,
        run: String,
        held_out: bool,
        checks: Vec<String>,
        caught: u32,
        planted: u32,
    },
    Check,
}

#[expect(
    clippy::derivable_impls,
    reason = "xtask opaque-macro rejects #[default] on enum variants"
)]
impl Default for Action {
    fn default() -> Self {
        Self::Show
    }
}

/// What was asked.
#[derive(Clone, Debug, Default)]
pub struct Args {
    pub action: Action,
    pub id: Option<String>,
    pub check: Option<PathBuf>,
    pub session: Option<String>,
    pub kb: Option<PathBuf>,
    pub cwd: PathBuf,
}

/// What to print and the exit code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub stdout: String,
    pub stderr: String,
    pub exit: u8,
}

fn failed(why: String) -> Shown {
    Shown {
        stdout: String::new(),
        stderr: format!("writfold kb flow: {why}\n"),
        exit: 1,
    }
}

fn refused(why: String) -> Shown {
    Shown {
        stdout: String::new(),
        stderr: format!("writfold kb flow: {why}\n"),
        exit: 2,
    }
}

fn ok_line(line: String) -> Shown {
    Shown {
        stdout: format!("{line}\n"),
        ..Shown::default()
    }
}

fn session_of(ws: &crate::workspace::Workspace, given: Option<&str>) -> String {
    given
        .map(str::to_owned)
        .or_else(|| ws.seat.session.clone())
        .unwrap_or_else(|| "default".to_owned())
}

/// Run `kb flow`.
pub fn run(args: &Args) -> Shown {
    let ws = match discover(args.kb.as_deref(), &args.cwd) {
        Ok(ws) => ws,
        Err(why) => return failed(why.to_string()),
    };
    let session = session_of(&ws, args.session.as_deref());
    match &args.action {
        Action::Show => run_show(&ws, args),
        Action::Status => ok_line(followed::status_line(&ws, &args.cwd, &session)),
        Action::Enter { flow_id, actor } => run_enter(&ws, &args.cwd, &session, flow_id, *actor),
        Action::Leave { actor } => run_leave(&ws, &session, *actor),
        Action::Similar { statement } => run_similar(&ws, &args.cwd, &session, statement),
        Action::Account => run_account(&ws, &args.cwd, &session),
        Action::Seal {
            gate,
            run,
            held_out,
            checks,
            caught,
            planted,
        } => run_seal(
            &ws,
            &args.cwd,
            run,
            SealSpec {
                gate: gate.clone(),
                held_out: *held_out,
                extra_paths: checks.clone(),
                caught: *caught,
                planted: *planted,
            },
        ),
        Action::Check => run_check(&ws, &args.cwd),
    }
}

fn run_enter(
    ws: &crate::workspace::Workspace,
    cwd: &std::path::Path,
    session: &str,
    flow_id: &str,
    actor: Actor,
) -> Shown {
    if !flow_text::flows(ws, cwd).iter().any(|f| f.id == flow_id) {
        return failed(format!("no flow {flow_id}"));
    }
    match followed::transition(ws, session, Some(flow_id), Entry::Named, actor) {
        Ok(_) => ok_line(followed::status_line(ws, cwd, session)),
        Err(why) => refused(why),
    }
}

fn run_leave(ws: &crate::workspace::Workspace, session: &str, actor: Actor) -> Shown {
    match followed::transition(ws, session, None, Entry::None, actor) {
        Ok(_) => ok_line("flow: none".to_owned()),
        Err(why) => refused(why),
    }
}

fn run_similar(
    ws: &crate::workspace::Workspace,
    cwd: &std::path::Path,
    session: &str,
    statement: &str,
) -> Shown {
    let top = crate::defs::files::enclosing(&ws.root, cwd).unwrap_or_else(|| cwd.to_path_buf());
    match followed::record_similar(ws, &top, session, statement) {
        Ok(checked) => ok_line(checked.message),
        Err(why) => refused(why),
    }
}

fn run_account(ws: &crate::workspace::Workspace, cwd: &std::path::Path, session: &str) -> Shown {
    let mut gate_lines = Vec::new();
    for manifest in seal::load_all(ws) {
        for g in &manifest.gates {
            for note in seal::status_notes(ws, &manifest.run, &g.gate) {
                gate_lines.push(format!("{}: {note}", g.gate));
            }
        }
    }
    ok_line(followed::end_account(ws, cwd, session, &gate_lines))
}

fn run_seal(
    ws: &crate::workspace::Workspace,
    cwd: &std::path::Path,
    run_id: &str,
    spec: SealSpec,
) -> Shown {
    let top = crate::defs::files::enclosing(&ws.root, cwd).unwrap_or_else(|| cwd.to_path_buf());
    let gate = spec.gate.clone();
    let held_out = spec.held_out;
    match seal::seal_run(ws, run_id, &top, &[spec]) {
        Ok(manifest) => {
            let count = manifest.gates.first().map_or(0, |g| g.files.len());
            ok_line(format!(
                "sealed gate {gate} for run {run_id} ({count} check file(s){})",
                if held_out { ", held-out" } else { "" }
            ))
        }
        Err(why) => failed(why),
    }
}

fn run_check(ws: &crate::workspace::Workspace, cwd: &std::path::Path) -> Shown {
    let top = crate::defs::files::enclosing(&ws.root, cwd).unwrap_or_else(|| cwd.to_path_buf());
    let uncovered = super::guidelines::uncovered_in_repo(&ws.root, &top);
    if uncovered.is_empty() {
        return ok_line("guidelines: all files covered".to_owned());
    }
    let lines: Vec<String> = uncovered
        .into_iter()
        .map(|p| format!("file {p} matches no guideline `applies_to` pattern"))
        .collect();
    Shown {
        stdout: String::new(),
        stderr: format!("{}\n", lines.join("\n")),
        exit: 2,
    }
}

fn run_show(ws: &crate::workspace::Workspace, args: &Args) -> Shown {
    let text = flow_text::show(ws, &args.cwd, args.id.as_deref());
    if text.is_empty() && args.id.is_some() {
        return failed(format!("no flow {}", args.id.as_deref().unwrap_or("")));
    }
    let Some(file) = &args.check else {
        return Shown {
            stdout: text,
            ..Shown::default()
        };
    };
    let held = match writfold_runtime::fs::read_file_to_string(file) {
        Ok(held) => held,
        Err(why) => return failed(format!("cannot read {}: {why}", file.display())),
    };
    match flow_text::same(&held, &text) {
        None => failed(format!(
            "{} has no block between {} and {}",
            file.display(),
            flow_text::BEGIN,
            flow_text::END
        )),
        Some(true) => Shown::default(),
        Some(false) => Shown {
            stdout: String::new(),
            stderr: format!(
                "{} holds a flow block that is not the generated text; next: replace it with the output of writfold kb flow show\n",
                file.display()
            ),
            exit: 2,
        },
    }
}
