//! `writfold kb flow show [ID] [--check FILE]` (#721): the generated text
//! of the flows in view, or a comparison of the block between the flow
//! markers of FILE with it (exit 2 when it differs).
use super::flow_text;
use crate::workspace::discover;
use std::path::PathBuf;

/// What was asked.
#[derive(Clone, Debug, Default)]
pub struct Args {
    pub id: Option<String>,
    pub check: Option<PathBuf>,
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
        stderr: format!("writfold kb flow show: {why}\n"),
        exit: 1,
    }
}

/// Run `flow show`.
pub fn run(args: &Args) -> Shown {
    let ws = match discover(args.kb.as_deref(), &args.cwd) {
        Ok(ws) => ws,
        Err(why) => return failed(why.to_string()),
    };
    let text = flow_text::show(&ws, &args.cwd, args.id.as_deref());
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
