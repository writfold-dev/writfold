//! The harness's inline terminal. No implicit current-run selection.
//! `--demo` plays the harness scaffold with mocks and touches no project.
//! `--script FILE` drives a scripted model through Core's real policy and
//! the `read` and `kb` tools (#483).
#![forbid(unsafe_code)]
mod core_policy;
mod demo;
mod edge;
mod editor;
mod inline;
mod journal;
mod live;
mod load;
mod pager;
mod pin;
mod present;
mod provider;
mod refusal;
mod script;
mod seen;
mod session;
mod site_event;
mod skills;
mod surface;
mod terminal;
mod theme;
mod tools;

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
    after_help = "New project? Review `writfold kb init --help`, then `writfold kb checkpoint --help` to create a run. For existing work, list runs with `writfold kb runs --open --kb DIR`."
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
    /// Run the standard load live in this terminal for this many seconds,
    /// with the prompt editor, for an outside script to measure (#453).
    #[arg(long, hide = true, conflicts_with_all = ["kb", "run", "demo", "load_test"])]
    load_live: Option<u64>,
    /// With --load-live: the main agent streams an answer instead of
    /// running a flooding tool.
    #[arg(long, hide = true, requires = "load_live")]
    load_text: bool,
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
    /// What to ask the model, with `--model`: one turn, then exit. Without
    /// it, `--model` opens the interactive session in this terminal.
    #[arg(long, requires = "model")]
    prompt: Option<String>,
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
        return load::print(seconds, &mut io::stdout().lock());
    }
    if let Some(seconds) = options.load_live {
        return load::live::play(seconds, options.load_text).map(|()| 0);
    }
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
    if options.model.is_some() && options.prompt.is_none() {
        return interactive(root, run, (options.model_id, options.session));
    }
    if let (Some(_), Some(prompt)) = (&options.model, &options.prompt) {
        let mut model = provider::OpenAi::from_env(options.model_id.clone())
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

/// The size of context, in tokens, at which a compaction is asked for
/// after a turn: `WRITFOLD_COMPACT_AT`, zero to turn it off (#454).
const COMPACT_AT: u64 = 120_000;

/// A real session in this terminal: the provider's model behind the same
/// engine, policy and tools, the key from the environment only.
fn interactive(
    root: PathBuf,
    run: String,
    (model_id, session): (Option<String>, Option<String>),
) -> io::Result<u8> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "the interactive session needs a terminal; give --prompt for one turn",
        ));
    }
    let limit = env::var("WRITFOLD_COMPACT_AT")
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(COMPACT_AT);
    let shown = model_id
        .clone()
        .unwrap_or_else(|| provider::DEFAULT_MODEL.to_owned());
    let make: live::Make = Box::new(move || {
        let model = provider::OpenAi::from_env(model_id)?;
        let cancel = model.canceller();
        Ok((
            Box::new(model) as Box<dyn writfold_harness::port::Model>,
            cancel,
        ))
    });
    let at = session::Where {
        kb: root,
        run,
        cwd: env::current_dir()?,
        session: session.unwrap_or_else(fresh_session),
        clock: None,
    };
    live::play::play(at, make, limit, &shown)
}

/// A session ID no other session has: the process and the time.
fn fresh_session() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("agent-{}-{nanos}", std::process::id())
}

fn main() -> ExitCode {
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
