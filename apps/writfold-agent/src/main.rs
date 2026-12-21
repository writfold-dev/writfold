//! The harness's inline terminal. Plain `writfold-agent` opens the session
//! on the project's KB and run ([`start`]).
//! `--demo` plays the harness scaffold with mocks and touches no project.
//! `--script FILE` drives a scripted model through Core's real policy and
//! the `read` and `kb` tools (#483).
#![forbid(unsafe_code)]
mod attempts;
mod auth;
mod cancels;
mod core_policy;
mod cursor;
mod demo;
mod digest;
mod edge;
mod editor;
mod inline;
mod journal;
mod live;
mod load;
mod login;
mod mcp;
mod pager;
mod pin;
mod present;
mod profiles;
mod provider;
mod queue;
mod recall;
mod refusal;
mod roots;
mod script;
mod seen;
mod session;
mod site_event;
mod skills;
mod standings;
mod start;
mod surface;
mod terminal;
mod theme;
mod tools;
mod trees;

use clap::Parser;
use std::{
    env,
    io::{self, IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
};
use writfold_kb::{self as kb, Request, Verb};

#[derive(Parser)]
#[command(
    version,
    about = "Writfold native terminal (development)",
    after_help = "Start: run `writfold-agent` (or `writfold`) in a terminal. It opens the interactive session on your KB, ~/kb unless --kb or the project's .writfold/kb.toml (kb = \"path\") says otherwise, and on the run that is current here, or a new one. Sign in with /login in the session, or `writfold-agent login | logout | status`. Several open runs and none current: pick one with --run (list them with `writfold kb runs --open`)."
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
    /// Drive a scripted model (no provider) through Core's policy at every
    /// site, with the `read` and `kb` tools, and print the transcript.
    #[arg(long, conflicts_with_all = ["prompt", "model_id", "record", "replay_provider"])]
    script: Option<PathBuf>,
    /// The model provider (default: openai). Needs its API key
    /// (`OPENAI_API_KEY`) or `/login`; with `--prompt`, one turn through
    /// the same engine, policy and tools as `--script`.
    #[arg(long, conflicts_with = "script", value_parser = ["openai"])]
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
    /// The session ID the ledger is kept under (default: a new one).
    #[arg(long)]
    session: Option<String>,
}

struct Project {
    root: PathBuf,
    cwd: PathBuf,
    run: String,
}

struct Reading {
    text: String,
    exit: u8,
}

impl Project {
    fn packet(&self) -> Reading {
        let request = Request {
            verb: Verb::Packet {
                run: Some(self.run.clone()),
            },
            kb: Some(self.root.clone()),
            cwd: self.cwd.clone(),
            budget: kb::DEFAULT_BUDGET,
            cursor: None,
            json: false,
            now: None,
            probe: kb::write::no_probe,
            contain: Default::default(),
        };
        match kb::run(&request) {
            Ok(out) => {
                let mut text = out.text;
                for report in out.report.iter().chain(&out.shown) {
                    for entry in &report.diagnostics {
                        text.push_str(&format!(
                            "\n{}: {}: {}",
                            entry.file, entry.code, entry.message
                        ));
                    }
                }
                if let Some(drawn) = out.drawn {
                    text.push('\n');
                    text.push_str(&drawn);
                }
                Reading {
                    text: editor::clean(&text),
                    exit: out.exit,
                }
            }
            Err(error) => Reading {
                text: editor::clean(&format!("Core: {error}")),
                exit: error.exit_code(),
            },
        }
    }
}

fn start(options: Options) -> io::Result<u8> {
    if let Some(seconds) = options.load_test {
        return load::print(seconds, options.children, &mut io::stdout().lock());
    }
    if let Some(seconds) = options.load_live {
        return load::live::play(seconds, options.load_text, options.load_decide).map(|()| 0);
    }
    let (record, replay) = (options.record.clone(), options.replay_provider.clone());
    let lenient = options.replay_lenient;
    let bare_once = options.once
        && options.kb.is_none()
        && options.run.is_none()
        && options.model.is_none()
        && options.prompt.is_none()
        && options.script.is_none()
        && !options.accept_tool_roots;
    if options.demo || bare_once {
        if options.once {
            return demo::once(&mut io::stdout().lock());
        }
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::other(
                "interactive mode needs a terminal; use --once",
            ));
        }
        return demo::play().map(|()| 0);
    }
    let cwd = env::current_dir()?;
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        return Err(io::Error::other("HOME is not set; pass --kb DIR"));
    };
    let both_given = options.kb.is_some() && options.run.is_some();
    let kb_chosen = match start::kb(options.kb.clone(), &cwd, &home) {
        Ok(kb) => kb,
        Err(why) => return Ok(refuse(&why)),
    };
    let root = kb_chosen.root.clone();
    if options.accept_tool_roots {
        return roots::accept::ask(&root, &cwd);
    }
    let run = match start::run(options.run.clone(), &root, &cwd) {
        Ok(run) => run,
        Err(why) => return Ok(refuse(&why)),
    };
    if !both_given {
        say(&start::line(&kb_chosen, &run));
    }
    let run = run.id;
    let wants_model = options.model.is_some()
        || options.prompt.is_some()
        || (options.script.is_none() && !options.once);
    if wants_model && options.prompt.is_none() {
        let tape = tape_of(&record, &replay, lenient).map_err(io::Error::other)?;
        return live::interactive(root, run, (options.model_id, options.session), tape);
    }
    if let (true, Some(prompt)) = (wants_model, &options.prompt) {
        let tape = tape_of(&record, &replay, lenient).map_err(io::Error::other)?;
        let mut model = provider::OpenAi::from_source(
            options.model_id.clone(),
            tape,
            auth::Source::standard(auth::OPENAI, Some(root.clone())),
            true,
        )
        .map_err(|why| io::Error::other(format!("cannot start the model: {why}")))?;
        let at = session::Where {
            kb: root,
            run,
            cwd: env::current_dir()?,
            session: options.session.clone().unwrap_or_else(fresh_session),
            clock: None,
        };
        let (code, _) =
            session::run_with(&at, prompt.clone(), &mut model, &mut io::stdout().lock())?;
        return Ok(code);
    }
    if let Some(file) = &options.script {
        let at = session::Where {
            kb: root,
            run,
            cwd: env::current_dir()?,
            session: options.session.clone().unwrap_or_else(fresh_session),
            clock: None,
        };
        let (code, _) = session::run(&at, file, &mut io::stdout().lock())?;
        return Ok(code);
    }
    let project = Project {
        root,
        cwd: env::current_dir()?,
        run,
    };
    if options.once {
        let reading = project.packet();
        io::stdout().lock().write_all(reading.text.as_bytes())?;
        return Ok(reading.exit);
    }
    Err(io::Error::other(
        "nothing to do: use --once, --script, --prompt or no option for the session",
    ))
}

/// What the operator is told, and exit 2.
fn refuse(why: &str) -> u8 {
    eprintln!("writfold-agent: {why}");
    2
}

/// One dim line on stderr, so nothing is chosen silently.
fn say(text: &str) {
    let dim = env::var_os("NO_COLOR").is_none() && io::stderr().is_terminal();
    if dim {
        eprintln!("\x1b[2m{text}\x1b[0m");
    } else {
        eprintln!("{text}");
    }
}

/// The recording or replay the options ask for, or none.
fn tape_of(
    record: &Option<PathBuf>,
    replay: &Option<PathBuf>,
    lenient: bool,
) -> Result<provider::Tape, String> {
    match (record, replay) {
        (Some(file), _) => provider::Tape::record(file),
        (_, Some(file)) => {
            provider::Tape::replay(file).map(|tape| if lenient { tape.lenient() } else { tape })
        }
        _ => Ok(provider::Tape::Off),
    }
}

/// A session ID no other session has: the process and the time.
fn fresh_session() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("agent-{}-{nanos}", std::process::id())
}

fn main() -> ExitCode {
    if let Some(code) = auth::cli::main_with(&env::args().skip(1).collect::<Vec<_>>()) {
        return code;
    }
    match start(Options::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!(
                "writfold-agent: {} (try --once for plain output)",
                editor::clean(&error.to_string())
            );
            ExitCode::FAILURE
        }
    }
}
