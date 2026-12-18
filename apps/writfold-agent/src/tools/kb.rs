//! `kb VERB ...`: one Core verb line, parsed by `writfold-app` and run in
//! process. Core's own output, trailer included, passes through unchanged;
//! the harness's trailer repeats its coverage, and an answer that says
//! required information is missing (exit 2) is a gap, not a failed call.
use super::failed;
use std::path::PathBuf;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};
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

#[derive(Clone)]
pub struct Kb {
    pub kb: PathBuf,
    pub cwd: PathBuf,
    pub session: String,
}

/// The coverage Core's own trailer states: `complete` is the whole of what
/// the verb enumerates; anything else, or no trailer, is a gap.
pub fn core_coverage(text: &str) -> Coverage {
    let said = text
        .lines()
        .rev()
        .find(|line| line.starts_with("# coverage="))
        .and_then(|line| line.split_whitespace().nth(1));
    match said {
        Some("coverage=complete") => Coverage::Whole,
        _ => Coverage::Unknown,
    }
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
        let out = match writfold_kb::run_as(&request, Some(&self.session)) {
            Ok(out) => out,
            Err(error) => return failed(format!("kb: {error}")),
        };
        let mut text = out.text;
        for report in out.report.iter().chain(&out.shown) {
            for entry in &report.diagnostics {
                text.push_str(&format!(
                    "\n{}: {}: {}",
                    entry.file, entry.code, entry.message
                ));
            }
        }
        let coverage = match out.exit {
            0 => core_coverage(&text),
            _ => Coverage::Unknown,
        };
        let verb = call.subject.split_whitespace().next().unwrap_or("");
        Outcome {
            status: if matches!(out.exit, 0 | 2) {
                Status::Ok
            } else {
                Status::Error
            },
            text: format!("{}\n# exit={}", text.trim_end(), out.exit),
            receipt: Receipt {
                record: None,
                source: Some(format!("kb:{verb}")),
                coverage,
                lines: None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_core_s_complete_is_whole() {
        let text = "row\n# coverage=complete records=3/3";
        assert_eq!(core_coverage(text), Coverage::Whole);
        assert_eq!(
            core_coverage("row\n# coverage=partial records=2/3"),
            Coverage::Unknown
        );
        assert_eq!(core_coverage("no trailer"), Coverage::Unknown);
    }
}
