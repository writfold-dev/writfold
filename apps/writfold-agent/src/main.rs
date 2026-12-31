//! The harness's inline terminal. Plain `writfold` starts it and it opens the session
//! on the project's KB and run ([`start`]).
//! `--demo` plays the harness scaffold with mocks and touches no project.
//! `--script FILE` drives a scripted model through Core's real policy and
//! tools (#483).
#![forbid(unsafe_code)]

// Linked for what it defines, C's `malloc`, `free`, `calloc`, `realloc` and
// `posix_memalign` (#1304, matching apps/writfold #1211); nothing here names
// an item of it.
#[cfg(target_env = "musl")]
use tikv_jemallocator as _;

/// The version `--version` prints and `/help` names.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How requests name the program: its name and version, and nothing about
/// the operator or the machine (#875).
pub const AGENT: &str = concat!("writfold/", env!("CARGO_PKG_VERSION"));

mod absent;
mod agents_cmd;
mod attempts;
mod auth;
#[cfg(test)]
mod authority_table;
mod cancels;
mod child_models;
mod choose;
mod clipboard;
mod colours;
mod compose;
mod core_policy;
mod count;
mod cursor;
mod declared;
mod definitions;
mod demo;
mod digest;
mod edge;
mod editor;
mod efforts;
mod faults;
mod filters;
mod folder_told;
mod full;
mod goal;
#[cfg(test)]
mod host_git;
mod inbox;
mod inline;
mod instructions;
mod journal;
mod last_word;
mod launch;
mod live;
mod load;
mod login;
mod look;
mod mcp;
mod moved;
mod names;
mod pager;
mod pictures;
mod pin;
mod present;
mod profiles;
mod provider;
mod providers;
mod queue;
mod quoted;
mod read_address;
mod recall;
mod record;
mod refusal;
mod roots;
mod runtime;
mod script;
mod seen;
mod select;
mod session;
mod sessions;
mod show;
mod signals;
mod site_event;
mod skills;
mod standings;
mod start;
mod surface;
mod terminal;
mod theme;
mod tools;
mod trees;
mod update;
mod usage;
mod wake;
mod work;
mod writer;

use clap::Parser;
use std::{env, io::Write, path::PathBuf, process::ExitCode};

/// The license notices of what the three released binaries link (#1275).
const NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES");

#[derive(Parser)]
struct LoadOptions {
    /// Run the terminal's load test (#453) for this many simulated seconds
    /// at 60 and 120 columns, without a terminal, and print the numbers.
    #[arg(long, hide = true, conflicts_with_all = ["kb", "run", "demo"])]
    load_test: Option<u64>,
    /// With --load-test: also run the engine alone with this many children,
    /// each streaming (#532).
    #[arg(long, hide = true, requires = "load_test")]
    children: Option<u32>,
    /// Run the standard load live in this terminal for this many seconds,
    /// with the prompt editor, for an outside script to measure (#453).
    #[arg(long, hide = true, conflicts_with_all = ["kb", "run", "demo", "load_test"])]
    load_live: Option<u64>,
    /// With --load-live: the main agent streams an answer instead of
    /// running a flooding tool.
    #[arg(long, hide = true, requires = "load_live")]
    load_text: bool,
    /// Raise three permission requests in the load live and write each
    /// answer to this file (the PTY script reads it).
    #[arg(long, hide = true, requires = "load_live")]
    load_decide: Option<std::path::PathBuf>,
}

#[derive(Parser)]
#[command(
    version,
    about = "The Writfold coding agent (started by `writfold`)",
    after_help = "Start: run `writfold` in a terminal. It opens the interactive session on your KB, ~/kb unless --kb or the project's .writfold/kb.toml (kb = \"path\") says otherwise, and on the run that is current here, or a new one. Sign in with /login in the session, or `writfold login | logout | status`. Several open runs and none current: pick one with --run (list them with `writfold kb runs --open`)."
)]
struct Options {
    /// Project knowledge base (default: the project's `.writfold/kb.toml`
    /// setting, else `~/kb`, created on first start).
    #[arg(long)]
    kb: Option<PathBuf>,
    /// Run ID from Core (default: the run current here, else a new run).
    #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
    run: Option<String>,
    /// Print the handover packet (or, with --demo, the transcript) and exit.
    #[arg(long)]
    once: bool,
    /// Play a canned harness session: mock model, mock tools, mock policy.
    /// Reads no project and calls no provider.
    #[arg(long, conflicts_with_all = ["kb", "run"])]
    demo: bool,
    #[command(flatten)]
    load: LoadOptions,
    /// Drive a scripted model (no provider) through Core's policy and tools
    /// at every site, and print the transcript.
    #[arg(long, conflicts_with_all = ["prompt", "model_id", "record", "replay_provider"])]
    script: Option<PathBuf>,
    /// The model provider (default: openai; also kimi, zai). Uses `/login` or the provider's API key env var.
    #[arg(long, conflicts_with = "script", value_parser = ["openai", "kimi", "zai"])]
    model: Option<String>,
    /// The provider's model ID (default: the adapter's current default).
    #[arg(long)]
    model_id: Option<String>,
    /// With `--model`: write each provider exchange to this new file, the
    /// key and the environment's secrets taken out (#470).
    #[arg(long, conflicts_with = "replay_provider")]
    record: Option<PathBuf>,
    /// With `--model`: serve the provider's answers from a recording made
    /// with `--record`. No network, no key.
    #[arg(long)]
    replay_provider: Option<PathBuf>,
    /// With `--replay-provider`: serve the next exchange in order even when
    /// a request differs (for another environment), printing each
    /// difference. Without it a differing request fails the step.
    #[arg(long, requires = "replay_provider")]
    replay_lenient: bool,
    /// What to ask the model, with `--model`: one turn, then exit. Without
    /// it, `--model` opens the interactive session in this terminal.
    #[arg(long)]
    prompt: Option<String>,
    /// Show the tool roots this project's `.writfold/harness.toml` declares
    /// and, when the operator answers yes, accept them on this machine.
    #[arg(long, conflicts_with_all = ["script", "model", "once"])]
    accept_tool_roots: bool,
    /// Do not give the model `AGENTS.md`, `CLAUDE.md` or your own notes
    /// (`[instructions] load = false` in your harness file does it for every
    /// session).
    #[arg(long)]
    no_instructions: bool,
    /// Start in this mode: how much you are asked. `confirm` asks before
    /// every change, `auto` beyond the work tree, `flow` to leave the
    /// sandbox.
    #[arg(long, value_name = "NAME", value_parser = ["confirm", "auto", "flow", "open"], conflicts_with = "open")]
    mode: Option<String>,
    /// Start with no sandbox and no questions: commands run as you, with your
    /// files, network and sign-ins.
    #[arg(long)]
    open: bool,
    /// Go on with an earlier session of this work tree: the one named, or
    /// the last one. `/resume` in a session lists them.
    #[arg(long, value_name = "ID", num_args = 0..=1, conflicts_with_all = ["session", "script", "once", "demo"])]
    resume: Option<Option<String>>,
    /// A second folder to treat as the work tree: a sibling repository or
    /// worktree. May be given more than once; `/work` lists them.
    #[arg(long, value_name = "DIR", conflicts_with_all = ["once", "demo"])]
    work: Vec<String>,
    /// Start without folders kept from earlier sessions (#1314).
    #[arg(long, conflicts_with_all = ["once", "demo"])]
    no_kept: bool,
    /// The session ID the ledger is kept under (default: a new one).
    #[arg(long)]
    session: Option<String>,
}

impl Options {
    /// The mode the command line asks for, if any.
    fn asked_mode(&self) -> Option<writfold_core::native::approval::Mode> {
        match self.open {
            true => Some(writfold_core::native::approval::Mode::Open),
            false => self.mode.as_deref().and_then(roots::modes::named),
        }
    }
}

#[tauten::startup]
fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(code) = choose::main_with(&args) {
        return code;
    }
    if let Some(code) = compose::main_with(&args) {
        return code;
    }
    if args == ["--licenses"] {
        return match std::io::stdout().lock().write_all(NOTICES.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    if let Some(code) = count::main_with(&args) {
        return code;
    }
    if let Some(code) = show::main_with(&args) {
        return code;
    }
    if let Some(code) = journal::contract::main_with(&args) {
        return code;
    }
    if let Some(code) = inbox::main_with(&args) {
        return code;
    }
    if let Some(code) = agents_cmd::main_with(&args) {
        return code;
    }
    if let Some(code) = trees::cli::main_with(&args) {
        return code;
    }
    if let Some(code) = auth::cli::main_with(&args) {
        return code;
    }
    let (filtered, bounds) = match inbox::extract_bounds(&args) {
        Ok(pair) => pair,
        Err(why) => {
            last_word::say(format_args!("writfold: {why}"));
            return ExitCode::from(2);
        }
    };
    let argv = std::iter::once("writfold-agent".to_owned()).chain(filtered);
    let ran = launch::start(Options::parse_from(argv), bounds);
    for (line, named) in trees::left::said_at_exit() {
        // Marked only where it was seen: the terminal may be gone, and at a
        // signal the output may be the null device (#1545). A later start
        // says it again.
        let wrote = writeln!(std::io::stderr(), "writfold: {line}").is_ok();
        if wrote && signals::came().is_none() {
            trees::left::named(&named);
        }
    }
    // After a signal the process dies of it (#1545).
    signals::die();
    match ran {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            // A dead standard error must not panic.
            let why = editor::clean(&error.to_string());
            let line = format!("writfold: {why} (try --once for plain output)");
            writeln!(std::io::stderr(), "{line}").unwrap_or_default();
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Options;
    use clap::CommandFactory;

    #[test]
    fn help_describes_script_and_model_without_stale_prose() {
        let help = Options::command().render_help().to_string();
        assert!(
            !help.contains("with the `read` and `kb` tools"),
            "stale --script help: {help}"
        );
        let model_section = help
            .split("--model <MODEL>")
            .nth(1)
            .and_then(|rest| rest.split("--model-id").next())
            .unwrap_or("");
        assert!(
            !model_section.contains("--prompt"),
            "--model should not explain --prompt: {model_section}"
        );
    }
}
