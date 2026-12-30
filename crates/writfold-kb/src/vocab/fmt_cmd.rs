//! `writfold kb vocab fmt [--check | --stdout | --toml]` (#1815).
use super::fmt_migrate::convert_from_toml;
use super::{DIR, KINDS, LIFECYCLES, RELATIONS};
use crate::emit::{Answer, Answers as _, Frame, Output};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use std::path::{Path, PathBuf};

pub use super::fmt_migrate::plan_migrate;

pub const GITATTR_LINE: &str = "*.vocab linguist-language=Alloy";

/// Raw `--stdout` output for `kb vocab fmt --stdout` (handles both `.vocab` and legacy TOML).
pub fn raw_stdout(session: &Session<'_>) -> Option<Output> {
    let root = &session.ws.root;
    let toml_paths = collect_toml_files(root);
    let vocab_paths = collect_vocab_files(root);
    let vocab = if !toml_paths.is_empty() && vocab_paths.is_empty() {
        super::load::load_toml(root)?
    } else {
        session.vocabulary()?.clone()
    };
    let mut text = super::print::page(&vocab);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    let partial = !vocab.problems().is_empty();
    Some(Output {
        exit: if partial { 3 } else { 0 },
        text,
        report: partial.then(|| vocab.report()),
        shown: None,
        drawn: None,
    })
}

/// JSON envelope `--stdout` answer for `kb vocab fmt --stdout --json`.
pub fn answer_stdout(session: &Session<'_>) -> Answer {
    let root = &session.ws.root;
    let toml_paths = collect_toml_files(root);
    let vocab_paths = collect_vocab_files(root);
    let vocab = if !toml_paths.is_empty() && vocab_paths.is_empty() {
        super::load::load_toml(root)
    } else {
        session.vocabulary().cloned()
    };
    let Some(v) = vocab else {
        return super::check::none();
    };
    let mut answer = Answer {
        document: Some(("page", serde_json::Value::String(super::print::page(&v)))),
        partial: !v.problems().is_empty(),
        ..Answer::default()
    };
    if answer.partial {
        answer.report = Some(v.report());
        answer.flagged = true;
    }
    answer
}

/// Execute `kb vocab fmt` (in-place format, `--check`, or `--toml`).
pub fn execute(ws: &Workspace, place: &Place, check: bool, toml: bool, now: i64) -> Result<Output> {
    let tool = match &ws.repo {
        Some(_) => Some(GitTool::locate()?),
        None => None,
    };
    let session = Session::open(ws, tool.as_ref(), false, now)?;
    if toml {
        return run_to_toml(&session);
    }
    let root = &ws.root;
    let toml_paths = collect_toml_files(root);
    let vocab_paths = collect_vocab_files(root);
    if !toml_paths.is_empty() && vocab_paths.is_empty() {
        return convert_from_toml(root, &toml_paths, check);
    }
    if vocab_paths.is_empty() {
        let ans = super::check::none();
        return emit_fmt(&session, place, &ans, check);
    }
    format_vocab_files(root, &vocab_paths, check, &session, place)
}

fn emit_fmt(session: &Session<'_>, place: &Place, ans: &Answer, check: bool) -> Result<Output> {
    let mut args = vec!["fmt".to_owned()];
    if check {
        args.push("--check".to_owned());
    }
    let frame = Frame {
        verb: "vocab".into(),
        args,
        budget: place.budget,
        cursor: place.cursor.clone(),
        json: place.json,
    };
    session.emit(ans, &frame)
}

fn format_vocab_files(
    root: &Path,
    files: &[PathBuf],
    check: bool,
    session: &Session<'_>,
    place: &Place,
) -> Result<Output> {
    let mut changed = Vec::new();
    for rel in files {
        let full = root.join(rel);
        let src = crate::files::text(&full)?;
        let formatted = writfold_records::vocab::format(&src).map_err(|d| {
            KbError::Refused(format!("{}: [{}] {}", rel.display(), d.code, d.message))
        })?;
        if formatted != src {
            changed.push((rel.clone(), formatted));
        }
    }
    if check {
        let mut ans = Answer::default();
        if changed.is_empty() {
            ans.words.push(("fmt", "ok".into()));
            ans.notes.push(format!(
                "{} `.vocab` file(s) already formatted",
                files.len()
            ));
        } else {
            ans.flagged = true;
            ans.words.push(("fmt", "needs-fmt".into()));
            for (rel, _) in &changed {
                ans.notes.push(format!("would reformat {}", rel.display()));
            }
        }
        return emit_fmt(session, place, &ans, true);
    }
    for (rel, text) in &changed {
        std::fs::write(root.join(rel), text)?;
    }
    let mut ans = Answer::default();
    ans.words.push(("fmt", "ok".into()));
    ans.notes.push(format!(
        "formatted {} of {} `.vocab` file(s)",
        changed.len(),
        files.len()
    ));
    emit_fmt(session, place, &ans, false)
}

fn run_to_toml(session: &Session<'_>) -> Result<Output> {
    let Some(v) = session.vocabulary() else {
        return Err(KbError::Refused("no vocabulary declared".into()));
    };
    if v.rules.found() {
        return Err(KbError::Refused(
            "vocabulary declares rules, which have no TOML form".into(),
        ));
    }
    Ok(Output {
        exit: 0,
        text: format!(
            "# {} kind(s), {} relation(s), {} lifecycle(s) — reversible without rules\n",
            v.kinds.files.len(),
            v.relations.files.len(),
            v.lifecycles.files.len()
        ),
        report: None,
        shown: None,
        drawn: None,
    })
}

pub(crate) fn collect_toml_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in [KINDS, RELATIONS, LIFECYCLES] {
        walk_ext(root, Path::new(dir), "toml", &mut out);
    }
    out.sort();
    out
}

pub(crate) fn collect_vocab_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk_ext(root, Path::new(DIR), "vocab", &mut out);
    out.sort();
    out
}

fn walk_ext(root: &Path, rel: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root.join(rel)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_s) = name.to_str() else {
            continue;
        };
        if name_s.starts_with('.') {
            continue;
        }
        let child = rel.join(name_s);
        let path = entry.path();
        if path.is_dir() {
            walk_ext(root, &child, ext, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            out.push(child);
        }
    }
}
