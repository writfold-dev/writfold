//! The harness's inline terminal. No implicit current-run selection.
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
    after_help = "Sign in: `writfold-agent login | logout | status` (or /login in a session). New project? Review `writfold kb init --help`, then `writfold kb checkpoint --help` to create a run. For existing work, list runs with `writfold kb runs --open --kb DIR`."
)]
struct Options {
    /// Project knowledge base. No implicit discovery.
    #[arg(long, required_unless_present_any = ["demo", "load_test", "load_live"])]
    kb: Option<PathBuf>,
    /// Explicit run ID from Core.
    #[arg(long, required_unless_present_any = ["demo", "load_test", "load_live"], value_parser = clap::builder::NonEmptyStringValueParser::new())]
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
    #[arg(long, requires_all = ["kb", "run"])]
    script: Option<PathBuf>,
    /// Run against a real model provider (needs its API key in the
    /// environment: `OPENAI_API_KEY`) with `--prompt`, through the same
    /// engine, policy and tools as `--script`.
    #[arg(long, requires_all = ["kb", "run"], conflicts_with = "script",
          value_parser = ["openai"])]
    model: Option<String>,
    /// The provider's model ID (default: the adapter's current default).
    #[arg(long, requires = "model")]
    model_id: Option<String>,
    /// With `--model`: write each provider exchange to this new file, the
    /// key and the environment's secrets taken out (#470).
    #[arg(long, requires = "model", conflicts_with = "replay_provider")]
    record: Option<PathBuf>,
    /// With `--model`: serve the provider's answers from a recording made
    /// with `--record`. No network, no key.
    #[arg(long, requires = "model")]
    replay_provider: Option<PathBuf>,
    /// With `--replay-provider`: serve the next exchange in order even when
    /// a request differs (for another environment), printing each
    /// difference. Without it a differing request fails the step.
    #[arg(long, requires = "replay_provider")]
    replay_lenient: bool,
    /// What to ask the model, with `--model`: one turn, then exit. Without
    /// it, `--model` opens the interactive session in this terminal.
    #[arg(long, requires = "model")]
    prompt: Option<String>,
    /// Show the tool roots this project's `.writfold/harness.toml` declares
    /// and, when the operator answers yes, accept them on this machine.
    #[arg(long, requires_all = ["kb", "run"], conflicts_with_all = ["script", "model", "once"])]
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
    let (Some(root), Some(run)) = (options.kb, options.run) else {
        if options.once {
            return demo::once(&mut io::stdout().lock());
        }
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::other(
                "interactive mode needs a terminal; use --once",
            ));
        }
        return demo::play().map(|()| 0);
    };
    if options.accept_tool_roots {
        return roots::accept::ask(&root, &env::current_dir()?);
    }
    if options.model.is_some() && options.prompt.is_none() {
        let tape = tape_of(&record, &replay, lenient).map_err(io::Error::other)?;
        return live::interactive(root, run, (options.model_id, options.session), tape);
    }
    if let (Some(_), Some(prompt)) = (&options.model, &options.prompt) {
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
        "with --kb and --run, use --once, --script or --model; the terminal is --demo",
    ))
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
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(done) = auth::cli::dispatch(&args) {
        return match done {
            Ok(code) => ExitCode::from(code),
            Err(why) => {
                eprintln!("writfold-agent: {}", editor::clean(&why));
                ExitCode::FAILURE
            }
        };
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
