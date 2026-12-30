//! `writfold-agent show` (#1843, #920): fleet counters or session transcript
//! folded from a recorded session journal via `journal::stream::StreamReader`.
//! Read-only: takes no lock, writes nothing, starts no model.
use crate::{last_word, sessions::Folder, start, theme::Theme};
use clap::Parser;
use std::{
    io::{self, IsTerminal as _, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

pub mod fold;
pub mod folder;
mod json;
pub mod model;
mod rows;
mod stream;
#[cfg(test)]
mod tests;
pub mod transcript;

/// The narrowest and widest columns the rows are laid at.
const WIDTHS: (usize, usize) = (80, 120);

#[derive(Parser)]
#[command(
    name = "writfold-agent show",
    about = "Inspect a recorded session journal (fleet counters or transcript)"
)]
struct Options {
    /// Session ID or journal file path to inspect (default: latest session).
    #[arg(value_name = "SESSION_OR_FILE", conflicts_with = "session")]
    target: Option<String>,
    /// Inspect one session of this work tree by ID.
    #[arg(long, value_name = "ID")]
    session: Option<String>,
    /// The project knowledge base whose journals are read (default: as a
    /// session would choose it).
    #[arg(long, value_name = "DIR")]
    kb: Option<PathBuf>,
    /// Print the session transcript as `--prompt` would have printed it.
    #[arg(long)]
    transcript: bool,
    /// Print the session transcript with each call's arguments and receipt.
    #[arg(long)]
    calls: bool,
    /// Print the counters (or transcript) as JSON.
    #[arg(long)]
    json: bool,
}

/// Handle `writfold-agent show ...`, or `None` when the command is another's.
pub fn main_with(args: &[String]) -> Option<ExitCode> {
    let (first, _) = args.split_first()?;
    if first != "show" {
        return None;
    }
    let options = match Options::try_parse_from(args) {
        Ok(options) => options,
        Err(why) => {
            let code = u8::try_from(why.exit_code()).unwrap_or(2);
            let told = why.print();
            return Some(ExitCode::from(if told.is_err() { 1 } else { code }));
        }
    };
    Some(match run(&options, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            last_word::say(format_args!("writfold: {why}"));
            ExitCode::FAILURE
        }
    })
}

fn looks_like_file(arg: &str) -> bool {
    arg.contains('/') || arg.ends_with(".jsonl") || Path::new(arg).is_file()
}

fn run(options: &Options, out: &mut impl Write) -> Result<(), String> {
    let (path, positional_session) = match &options.target {
        Some(arg) if looks_like_file(arg) => (PathBuf::from(arg), false),
        Some(session_id) => (resolve_journal(Some(session_id), options.kb.clone())?, true),
        None => (
            resolve_journal(options.session.as_deref(), options.kb.clone())?,
            false,
        ),
    };
    let transcript_mode =
        options.transcript || options.calls || (positional_session && !options.json);
    if transcript_mode {
        return transcript::print(&path, options.calls, options.json, out);
    }
    let report = folder::fold_path(&path)?;
    let said = |why: io::Error| why.to_string();
    if options.json {
        writeln!(out, "{}", json::of(&report)).map_err(said)?;
        return Ok(());
    }
    let theme = Theme::detect();
    let width = match io::stdout().is_terminal() {
        true => crossterm::terminal::size().map_or(WIDTHS.0, |(columns, _)| usize::from(columns)),
        false => WIDTHS.0,
    };
    for line in rows::of(&report, width.min(WIDTHS.1), theme.measure()) {
        crate::theme::write_line(out, &theme, line.trim_end()).map_err(said)?;
    }
    Ok(())
}

fn resolve_journal(session: Option<&str>, kb: Option<PathBuf>) -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().map_err(|why| why.to_string())?;
    let home = std::env::home_dir().ok_or("no home folder")?;
    let kb = start::kb(kb, &cwd, &home)?;
    if !kb.root.exists() {
        return Err("no knowledge base found for this work tree".to_owned());
    }
    let folder = Folder::of(&kb.root, &cwd)?;
    if let Some(id) = session {
        folder.check_read(id)?;
        return Ok(folder.path(id));
    }
    latest_journal(&folder.journals())
        .ok_or_else(|| "no session journal found for this work tree".to_owned())
}

fn latest_journal(paths: &[PathBuf]) -> Option<PathBuf> {
    paths
        .iter()
        .max_by_key(|path| {
            let mtime = std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .ok();
            (mtime, path.file_name().map(std::ffi::OsStr::to_os_string))
        })
        .cloned()
}

#[cfg(test)]
pub(crate) fn run_to_string(file: &std::path::Path, as_json: bool) -> Result<String, String> {
    let options = Options {
        target: Some(file.display().to_string()),
        session: None,
        kb: None,
        transcript: false,
        calls: false,
        json: as_json,
    };
    let mut buf = Vec::new();
    run(&options, &mut buf)?;
    String::from_utf8(buf).map_err(|why| why.to_string())
}
