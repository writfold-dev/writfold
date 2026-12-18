//! The harness's real tools (#483): `read` a file or a line range of the
//! work tree, and `kb`, one Core verb line run in process. Each performs
//! its effect and nothing else; whether it may run was decided at its
//! site. Tested-only adapters: file and Git IO, argument splitting.
use std::path::{Path, PathBuf};
use std::process::Command;
use writfold_core::extent::Lines;
use writfold_harness::{
    port::Tools,
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
};
use writfold_kb::Request;

/// The verbs the `kb` tool runs: Core's reads, plus the gate, plan and
/// checkpoint verbs a turn needs. `hook` and `guard check|record` are the
/// sites' own and are never a tool.
pub const KB_VERBS: [&str; 18] = [
    "brief",
    "context",
    "why",
    "status",
    "find",
    "impact",
    "path",
    "uses",
    "timeline",
    "stale",
    "check",
    "lint",
    "runs",
    "resume",
    "delta",
    "gate",
    "plan",
    "checkpoint",
];

fn failed(text: String) -> Outcome {
    Outcome {
        status: Status::Error,
        text,
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

/// `read PATH [La-Lb]`: lines of a file in the work tree.
pub struct Read {
    pub tree: PathBuf,
}

/// `L5-L9`, `5-9` or `L5`: the first line and how many, 1-based.
fn range(args: &str) -> Option<(u64, u64)> {
    let args = args.trim();
    if args.is_empty() {
        return None;
    }
    let number = |text: &str| text.trim().trim_start_matches('L').parse::<u64>().ok();
    let (first, last) = match args.split_once('-') {
        Some((a, b)) => (number(a)?, number(b)?),
        None => (number(args)?, number(args)?),
    };
    (first >= 1 && last >= first).then(|| (first, last.saturating_sub(first).saturating_add(1)))
}

/// The commit a clean file is read at, else `worktree`.
fn pinned_at(tree: &Path, path: &str) -> String {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(tree)
            .args(args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    match (
        git(&["rev-parse", "--short", "HEAD"]),
        git(&["status", "--porcelain", "--", path]),
    ) {
        (Some(head), Some(changes)) if changes.is_empty() && !head.is_empty() => head,
        _ => "worktree".to_owned(),
    }
}

impl Tool for Read {
    fn name(&self) -> &'static str {
        "read"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn run(&self, call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let file = self.tree.join(&call.subject);
        let inside = std::fs::canonicalize(&file)
            .ok()
            .zip(std::fs::canonicalize(&self.tree).ok())
            .is_some_and(|(file, tree)| file.starts_with(tree));
        if !inside {
            return failed(format!("{} is not a file in the work tree", call.subject));
        }
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(why) => return failed(format!("{}: {why}", call.subject)),
        };
        let all: Vec<&str> = text.lines().collect();
        let total = u64::try_from(all.len()).unwrap_or(u64::MAX);
        let (first, wanted) = range(&call.args).unwrap_or((1, total.max(1)));
        let taken: Vec<&str> = all
            .iter()
            .skip(usize::try_from(first.saturating_sub(1)).unwrap_or(usize::MAX))
            .take(usize::try_from(wanted).unwrap_or(usize::MAX))
            .copied()
            .collect();
        let returned = u64::try_from(taken.len()).unwrap_or(u64::MAX);
        let coverage = match (first, returned) {
            (1, n) if n == total => Coverage::Whole,
            _ => Coverage::Partial {
                left: total.saturating_sub(returned),
            },
        };
        let last = first.saturating_add(returned).saturating_sub(1).max(first);
        let at = pinned_at(&self.tree, &call.subject);
        Outcome {
            status: Status::Ok,
            text: taken.join("\n"),
            receipt: Receipt {
                record: None,
                source: Some(format!("{}@{at}#L{first}-L{last}", call.subject)),
                coverage,
                lines: Some(Lines {
                    first,
                    returned,
                    total,
                }),
            },
        }
    }
}

/// `kb VERB ...`: one Core verb line, parsed and run in process.
pub struct Kb {
    pub kb: PathBuf,
    pub cwd: PathBuf,
    pub session: String,
}

impl Kb {
    fn request(&self, line: &str) -> Result<Request, String> {
        let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        let verb = args.first().map(String::as_str).unwrap_or("");
        if !KB_VERBS.contains(&verb) {
            return Err(format!(
                "kb {verb}: not a verb the kb tool runs ({})",
                KB_VERBS.join(", ")
            ));
        }
        if args
            .iter()
            .any(|arg| arg == "--kb" || arg.starts_with("--kb="))
        {
            return Err("kb: the session's KB is fixed; --kb is not accepted".into());
        }
        let mut request = match writfold_app::kb::args::parse(&args, self.cwd.clone()) {
            writfold_app::kb::args::Parsed::Request(request) => *request,
            writfold_app::kb::args::Parsed::Usage(message) => return Err(message),
            writfold_app::kb::args::Parsed::Refused(error) => return Err(error.to_string()),
            writfold_app::kb::args::Parsed::Help(text) => return Err(text.to_string()),
        };
        request.kb = Some(self.kb.clone());
        Ok(request)
    }
}

impl Tool for Kb {
    fn name(&self) -> &'static str {
        "kb"
    }

    fn kind(&self) -> Kind {
        Kind::Kb
    }

    fn run(&self, call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let request = match self.request(&call.subject) {
            Ok(request) => request,
            Err(why) => return failed(why),
        };
        match writfold_kb::run_as(&request, Some(&self.session)) {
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
                Outcome {
                    status: if matches!(out.exit, 0 | 2) {
                        Status::Ok
                    } else {
                        Status::Error
                    },
                    text: format!("{}\n# exit={}", text.trim_end(), out.exit),
                    receipt: Receipt {
                        record: None,
                        source: Some(format!("writfold kb {}", call.subject.trim())),
                        coverage: Coverage::Unknown,
                        lines: None,
                    },
                }
            }
            Err(error) => failed(format!("kb: {error}")),
        }
    }
}

/// The session's tools: exactly `read` and `kb`.
pub struct CoreTools {
    pub read: Read,
    pub kb: Kb,
}

impl Tools for CoreTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        match name {
            "read" => Some(&self.read),
            "kb" => Some(&self.kb),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::range;

    #[test]
    fn ranges_are_one_based_and_ordered() {
        assert_eq!(range("L5-L9"), Some((5, 5)));
        assert_eq!(range("5-9"), Some((5, 5)));
        assert_eq!(range("L3"), Some((3, 1)));
        assert_eq!(range("9-5"), None);
        assert_eq!(range("0-2"), None);
        assert_eq!(range(""), None);
    }
}
