//! `writfold kb flow show [ID] [--check FILE] [--kb DIR] [--cwd DIR]`
//! (#721): its flags, handed to `writfold_kb::guard::flow_verb`. Exit 0, 2
//! when a checked block differs, 1 on usage.
use super::Outcome;
use std::path::PathBuf;
use writfold_kb::guard::flow_verb::{Args, run};

pub const HELP: &str = "usage: writfold kb flow show [ID] [--check FILE] [--kb DIR] [--cwd DIR]
Prints the text generated from the flows in .writfold/flows/: per row, the
effect it guards, what it owes and the row's own sentence. The same files
give the same bytes. With --check FILE, compares the block between
<!-- writfold flow --> and <!-- /writfold flow --> in FILE with it and
exits 2 when they differ.
";

fn parse(words: &[String], cwd: PathBuf) -> Result<Args, String> {
    let mut args = Args {
        cwd,
        ..Args::default()
    };
    let mut rest = words.iter();
    if rest.next().map(String::as_str) != Some("show") {
        return Err("only `flow show` exists".into());
    }
    while let Some(word) = rest.next() {
        let mut value = || {
            rest.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{word} needs a value"))
        };
        match word.as_str() {
            "--check" => args.check = Some(value()?),
            "--kb" => args.kb = Some(value()?),
            "--cwd" => args.cwd = value()?,
            id if !id.starts_with('-') && args.id.is_none() => args.id = Some(id.to_owned()),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(args)
}

/// `writfold kb flow <words>` in `cwd`.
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
            stderr: format!("writfold kb flow: {why}\n{HELP}"),
            code: 1,
        },
    }
}
