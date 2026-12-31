//! `writfold kb`: Git-native project continuity reads (KB v1). Argument
//! parsing and exit codes only; every decision lives in `writfold-kb`.
pub mod args;
mod check;
mod checkpoint;
mod cite;
pub mod cli;
mod deliver;
mod deliver_parts;
pub mod effects;
mod export;
mod find_where;
mod flags;
mod flow;
mod gate;
mod guard;
mod handoff;
mod hook;
mod investigation;
mod kinds;
mod lists;
mod observe;
mod plan;
mod proposals;
mod propose_alias;
mod propose_flow;
mod reports;
pub use reports::{secrets as private_values, who};
mod selftest;
mod set;
mod shown;
mod snapshots;
mod split;
mod taught;
mod usage;
mod verbs;
mod walks;
mod writes;

pub use writfold_kb::diag::Style;

pub use usage::USAGE;

/// The process outcome: text for stdout, text for stderr, exit code.
pub struct Outcome {
    pub stdout: String,
    pub stderr: String,
    pub code: u8,
}

/// Run `writfold kb <args>` in `cwd`, diagnostics plain.
pub fn main(args: &[String], cwd: std::path::PathBuf) -> Outcome {
    let styles = Styles {
        stdout: Style::plain(),
        stderr: Style::plain(),
    };
    main_styled(args, cwd, &styles)
}

/// How diagnostics are drawn on each stream: the caller decides colour
/// and width (a terminal, `NO_COLOR`, `TERM=dumb`).
pub struct Styles {
    pub stdout: Style,
    pub stderr: Style,
}

/// Let guard rules read `writfold kb` lines with this program's parser. A
/// host that asks the guards without running a verb here calls it first.
pub fn judge_own_lines() {
    writfold_kb::shell::read_by(split::tail);
}

/// Run `writfold kb <args>` in `cwd`, diagnostics drawn in `styles`
/// (`--color always|never` overrides the caller's choice).
pub fn main_styled(args: &[String], cwd: std::path::PathBuf, styles: &Styles) -> Outcome {
    judge_own_lines();
    let home = from_home(args, &cwd);
    let mut outcome = routed(args, cwd, styles);
    if let Some(kb) = home {
        let line = format!(
            "writfold kb: no KB named or above here, using ~/kb ({})\n",
            kb.display()
        );
        outcome.stderr.insert_str(0, &line);
    }
    outcome
}

/// The `~/kb` this command is answered from unasked (#1676); none for a
/// hook or a guard, which it does not answer, or a verb that reads no KB.
fn from_home(args: &[String], cwd: &std::path::Path) -> Option<std::path::PathBuf> {
    let named = args.iter().any(|a| a == "--kb" || a.starts_with("--kb="));
    let none = match args {
        [] => true,
        [first, rest @ ..] => {
            matches!(first.as_str(), "hook" | "init" | "help")
                || (first == "vocab" && rest.first().is_some_and(|v| v == "help"))
                || (first == "guard" && rest.first().is_some_and(|v| v == "check" || v == "record"))
                || args.iter().any(|a| a == "--help" || a == "-h")
        }
    };
    (!named && !none).then(|| writfold_kb::workspace::fallback(cwd))?
}

fn routed(args: &[String], cwd: std::path::PathBuf, styles: &Styles) -> Outcome {
    if let Some((first, rest)) = args.split_first()
        && first == "hook"
    {
        return hook::main(rest, cwd);
    }
    // Not through clap: its own flags and help (`kb help export` too).
    match args {
        [first, rest @ ..] if first == "export" => return export::main(rest, cwd),
        [help, verb] if help == "help" && verb == "export" => {
            return export::main(&["--help".to_owned()], cwd);
        }
        // The language's reference page: no KB is asked.
        [vocab, help] if vocab == "vocab" && help == "help" => {
            return Outcome {
                stdout: writfold_kb::vocab::print::REFERENCE.to_owned(),
                stderr: String::new(),
                code: 0,
            };
        }
        _ => {}
    }
    if let [first, rest @ ..] = args
        && first == "flow"
    {
        return flow::main(rest, cwd);
    }
    if let [first, second, rest @ ..] = args
        && first == "guard"
        && second == "selftest"
    {
        return selftest::main(rest, cwd);
    }
    if let [first, second, rest @ ..] = args
        && first == "guard"
        && (second == "check" || second == "record")
    {
        return check::main(rest, cwd, second == "record");
    }
    let styles = coloured(args, styles);
    if let Some(outcome) = overview(args) {
        return outcome;
    }
    let request = match args::parse(args, cwd) {
        args::Parsed::Request(request) => request,
        args::Parsed::Help(text) => return said(text, styles.stdout.colour, 0),
        args::Parsed::Refused(error) => {
            let mut refused = said(error.render(), styles.stderr.colour, 1);
            refused.stderr.push_str(&taught::after(args));
            return refused;
        }
        args::Parsed::Usage(message) => {
            return Outcome {
                stdout: String::new(),
                stderr: format!("writfold kb: {message}\n{}", taught::after(args)),
                code: 1,
            };
        }
    };
    let session = writfold_kb::seat::session_from_env();
    match writfold_kb::run_as(&request, session.as_deref()) {
        Ok(output) => Outcome {
            stderr: shown::stderr(&output, &styles.stderr),
            stdout: shown::stdout(&output, &styles.stdout),
            code: output.exit,
        },
        Err(error) => Outcome {
            stdout: String::new(),
            stderr: shown::error(&error, &styles.stderr),
            code: error.exit_code(),
        },
    }
}

/// `kb`, `kb help`, `kb --help` and `--help` before any verb: the overview.
/// `kb help <verb>` is that verb's help.
fn overview(args: &[String]) -> Option<Outcome> {
    let first = args.first().map(String::as_str);
    let verb = |v: &str| cli::VERBS.contains(&v);
    let help = |a: &String| matches!(a.as_str(), "--help" | "-h");
    let text = match (first, args.get(1)) {
        (None, _) => {
            return Some(Outcome {
                stdout: String::new(),
                stderr: format!("writfold kb: missing verb\n{USAGE}\n"),
                code: 1,
            });
        }
        (Some("help"), Some(v)) if verb(v) => {
            let mut command = cli::command();
            command.build();
            let rendered = command.find_subcommand_mut(v).map(|c| c.render_help());
            rendered.map_or_else(|| USAGE.to_owned(), |r| r.to_string())
        }
        // `record|propose <kind> --help`: that kind's options only (#85).
        (Some(v @ ("record" | "propose")), Some(kind))
            if kinds::options(kind).is_some() && args.iter().any(help) =>
        {
            cli::kind_command(v, kind).render_help().to_string()
        }
        (Some("help" | "--help" | "-h"), _) => USAGE.to_owned(),
        (Some(v), _) if !verb(v) && args.iter().any(help) => USAGE.to_owned(),
        _ => return None,
    };
    Some(Outcome {
        stdout: format!("{}\n", text.trim_end()),
        stderr: String::new(),
        code: 0,
    })
}

/// The styles with `--color always|never` applied (the last one given).
fn coloured(args: &[String], styles: &Styles) -> Styles {
    let at = args
        .iter()
        .rposition(|a| a == "--color" || a.starts_with("--color="));
    let value = at.and_then(|i| match args[i].split_once('=') {
        Some((_, v)) => Some(v.to_owned()),
        None => args.get(i + 1).cloned(),
    });
    let pick = |style: &Style| Style {
        colour: match value.as_deref() {
            Some("always") => true,
            Some("never") => false,
            _ => style.colour,
        },
        ..*style
    };
    Styles {
        stdout: pick(&styles.stdout),
        stderr: pick(&styles.stderr),
    }
}

/// Text clap rendered, coloured or plain, on stdout (exit 0) or stderr.
fn said(text: clap::builder::StyledStr, colour: bool, code: u8) -> Outcome {
    let text = match colour {
        true => text.ansi().to_string(),
        false => text.to_string(),
    };
    let (stdout, stderr) = match code {
        0 => (text, String::new()),
        _ => (String::new(), text),
    };
    Outcome {
        stdout,
        stderr,
        code,
    }
}
