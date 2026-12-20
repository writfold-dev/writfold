//! `writfold kb guard selftest [--hooks FILE] [--kb DIR] [--cwd DIR]
//! [--json]` (#717): its flags, handed to `writfold_kb::guard::selftest`.
//! Exit 0 when whole, 2 on any finding, 1 on usage.
use super::Outcome;
use std::path::PathBuf;
use writfold_kb::guard::selftest::{Args, run};

pub const HELP: &str =
    "usage: writfold kb guard selftest [--hooks FILE] [--kb DIR] [--cwd DIR] [--json]
Proves, before a session, that this host's guards would run: reads the
host's hook registrations (--hooks, else the plugin's own hooks/hooks.json),
runs each registered command line as written with a probe event, and expects
its one-line answer within the registration's timeout. Reports a command
that does not answer, a site Core has and the file does not register, a rule
the PreToolUse matcher does not show, and a required rule that did not load.
Writes nothing (no ledger line, mark, log entry or draft). It cannot see a
host that does not read that file. Exit 0 when whole, 2 on any finding.
";

fn parse(words: &[String], cwd: PathBuf) -> Result<Args, String> {
    let mut args = Args {
        cwd,
        ..Args::default()
    };
    let mut rest = words.iter();
    while let Some(flag) = rest.next() {
        let mut value = || {
            rest.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--json" => args.json = true,
            "--hooks" => args.hooks = Some(value()?),
            "--kb" => args.kb = Some(value()?),
            "--cwd" => args.cwd = value()?,
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(args)
}

/// `writfold kb guard selftest <words>` in `cwd`.
pub fn main(words: &[String], cwd: PathBuf) -> Outcome {
    if words.iter().any(|w| w == "--help" || w == "-h") {
        return Outcome {
            stdout: HELP.into(),
            stderr: String::new(),
            code: 0,
        };
    }
    match parse(words, cwd) {
        Ok(args) => {
            let done = run(&args);
            Outcome {
                stdout: done.stdout,
                stderr: done.stderr,
                code: done.exit,
            }
        }
        Err(why) => Outcome {
            stdout: String::new(),
            stderr: format!("writfold kb guard selftest: {why}\n{HELP}"),
            code: 1,
        },
    }
}
