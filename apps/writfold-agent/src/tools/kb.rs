//! `kb VERB ...`: one Core verb line, parsed by `writfold-app` and run in
//! process. Core's own output, trailer included, passes through unchanged;
//! the harness's trailer repeats its coverage, and an answer that says
//! required information is missing (exit 2) is a gap, not a failed call.
//! The line is split into words as a shell would for plain quoting: text
//! in single or double quotes is one word, so `find "timeout default"`
//! is one query; a quote left open is refused, never guessed at.
mod note;
mod words;

use super::failed;
use std::path::PathBuf;
pub use words::words;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Allowed, Call, Coverage, Kind, Outcome, Receipt, Status, Tool};
use writfold_harness::wants::{Act, At, Want};
use writfold_harness::wants::{Places, Wants};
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
    /// The agents' own trees: a child's verbs run with its tree as their
    /// working directory, against the session's KB (#526).
    pub trees: crate::trees::Trees,
    /// The tool roots a gate's contained command is given (#456), as `run`'s.
    pub roots: crate::roots::Shared,
    /// Esc ends a gate's command as it ends a `run` (#871).
    pub stops: std::sync::Arc<super::run::stops::Stops>,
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

/// A reading verb that also writes a file at a path the line names: the
/// `kb` tool's effect is a read, which no edit or command grant bounds.
fn writes_a_file(verb: &writfold_kb::Verb) -> bool {
    use writfold_kb::Verb;
    match verb {
        Verb::At { verb, .. } | Verb::Narrowed { verb, .. } => writes_a_file(verb),
        verb => matches!(
            verb,
            Verb::Impact {
                manifest: Some(_),
                ..
            }
        ),
    }
}

/// Whether a gate may have the network it declares: the network is held for
/// this call, and its agent has it or the operator said yes to it.
pub(crate) fn network_approved(granted: &Allowed) -> bool {
    granted.holds(Act::Reach, At::Beyond) && (granted.answered || granted.agent.network)
}

impl Kb {
    fn request(
        &self,
        line: &str,
        (agent, call): (writfold_harness::id::AgentId, u64),
        approved: bool,
    ) -> Result<Request, String> {
        let cwd = self.trees.root(agent, &self.cwd)?;
        let args = words(line)?;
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
        let mut request = match writfold_app::kb::args::parse(&args, cwd) {
            writfold_app::kb::args::Parsed::Request(request) => *request,
            writfold_app::kb::args::Parsed::Usage(message) => return Err(message),
            writfold_app::kb::args::Parsed::Refused(error) => return Err(error.to_string()),
            writfold_app::kb::args::Parsed::Help(text) => return Err(text.to_string()),
        };
        if writes_a_file(&request.verb) {
            return Err(format!(
                "kb: --manifest writes a file, and the kb tool writes none; next: run `writfold kb {line}` in a shell"
            ));
        }
        request.kb = Some(self.kb.clone());
        // A gate's command through the agent is contained or not run (#456).
        request.contain = writfold_kb::gate::contain::Contain {
            door: writfold_core::native::run::Door::Agent,
            tools: self.roots.now().tools(),
            approved,
            by: Some(format!("{}:{call}", self.session)),
            stop: None,
        };
        Ok(request)
    }
}

impl Kb {
    /// The operator's look (#857): the same runner, no call and no record.
    /// Core's rows and its exit code.
    pub fn look(&self, line: &str) -> Result<(String, u8), String> {
        let request = self.request(line, (writfold_harness::id::AgentId::MAIN, u64::MAX), false)?;
        if !crate::look::reads(&request.verb) {
            return Err(format!(
                "/kb only reads: run `writfold kb {line}` in a shell"
            ));
        }
        let out = writfold_kb::run_as(&request, Some(&self.session))
            .map_err(|error| format!("kb: {error}"))?;
        Ok((out.text, out.exit))
    }
}

impl Kb {
    /// Run one verb line, a gate's network as `network` says.
    fn verb(
        &self,
        call: &Call,
        (network, free): (bool, bool),
        progress: &mut dyn FnMut(&str),
    ) -> Outcome {
        let mut request = match self.request(&call.subject, (call.agent, call.id.0), network) {
            Ok(request) => request,
            Err(why) => return failed(why),
        };
        request.contain.stop = Some(self.stops.flag(call.id, call.agent));
        let ran = self.run_verb(&mut request, free);
        self.stops.done(call.id);
        let (out, undeclared) = match ran {
            Ok(ran) => ran,
            Err(error) => return failed(format!("kb: {error}")),
        };
        if out.exit == 0
            && let Some(row) = note::written(&call.subject, &out.text)
        {
            progress(&row);
        }
        let mut text = out.text;
        if undeclared {
            text = format!("{}\n{UNDECLARED}", text.trim_end());
        }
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
        let verb = words(&call.subject)
            .ok()
            .and_then(|all| all.into_iter().next())
            .unwrap_or_default();
        Outcome {
            did: Vec::new(),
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

/// What the result says of a gate that ran with no `outputs` to contain it
/// by; its receipt says `contained = false` and names none.
const UNDECLARED: &str = "no outputs were declared by this gate, so it ran outside the sandbox and its receipt says contained = false";

impl Kb {
    /// Run the line through the agent's door. A call that holds the free run
    /// takes the command-line door for a gate that declares no `outputs`
    /// (#1350): the refusal recorded nothing. Says whether it did.
    fn run_verb(
        &self,
        request: &mut Request,
        free: bool,
    ) -> Result<(writfold_kb::emit::Output, bool), String> {
        match writfold_kb::run_as(request, Some(&self.session)) {
            Err(why) if free && why.to_string().contains("declares no `outputs`") => {
                request.contain.door = writfold_core::native::run::Door::Cli;
                let ran = writfold_kb::run_as(request, Some(&self.session));
                ran.map(|out| (out, true)).map_err(|why| why.to_string())
            }
            ran => ran.map(|out| (out, false)).map_err(|why| why.to_string()),
        }
    }
}

impl Tool for Kb {
    fn name(&self) -> &'static str {
        "kb"
    }

    fn kind(&self) -> Kind {
        Kind::Kb
    }

    /// A free run a `no` took is one it can do without: it runs contained.
    fn does_without(&self, lost: &Want) -> bool {
        lost.act == Act::Run && lost.at == At::Guarded
    }

    fn effects(&self, _: AgentId, want: &Call, _: &dyn Places) -> Result<Wants, String> {
        crate::tools::effects::kb(want)
    }

    fn cancel(&self, call: &Call) {
        self.stops.stop(call.id);
    }

    fn run(&self, call: &Call, allowed: &Allowed, progress: &mut dyn FnMut(&str)) -> Outcome {
        self.verb(call, (network_approved(allowed), allowed.free()), progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_text_is_one_word_and_an_open_quote_is_refused() {
        let split = |line: &str| words(line).unwrap_or_default();
        assert_eq!(
            split("find timeout  default"),
            ["find", "timeout", "default"]
        );
        assert_eq!(
            split("find \"timeout default\""),
            ["find", "timeout default"]
        );
        assert_eq!(split("find 'a \"b\"' c"), ["find", "a \"b\"", "c"]);
        assert_eq!(split("find --q=\"a b\""), ["find", "--q=a b"]);
        assert_eq!(split("find \"\""), ["find", ""]);
        assert_eq!(split("  "), Vec::<String>::new());
        assert!(words("find \"timeout default").is_err());
    }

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

#[cfg(test)]
mod network_tests {
    use super::*;
    use writfold_harness::id::AgentId;

    fn kb_with_gate(network: bool) -> Result<(Kb, writfold_runtime::testdir::Dir), String> {
        let base = writfold_runtime::testdir::Dir::new(&format!("kbnet-{network}"))
            .map_err(|e| e.to_string())?;
        let gates = base.join(".writfold/gates");
        std::fs::create_dir_all(&gates).map_err(|e| e.to_string())?;
        let extra = if network {
            "outputs = []\nnetwork = \"allowed\"\n"
        } else {
            "outputs = []\n"
        };
        std::fs::write(
            gates.join("fetch.toml"),
            format!("schema = \"writfold-gate/1\"\nid = \"fetch\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 5\nscope = [\"a.rs\"]\n{extra}"),
        )
        .map_err(|e| e.to_string())?;
        let kb = Kb {
            kb: base.to_path_buf(),
            cwd: base.to_path_buf(),
            session: "s".into(),
            roots: Default::default(),
            stops: Default::default(),
            trees: Default::default(),
        };
        Ok((kb, base))
    }

    /// A gate with no `outputs` is refused to a contained call, and runs
    /// for one that holds the free run, which the result says (#1350).
    #[test]
    fn a_gate_with_no_outputs_runs_only_with_the_free_run() -> Result<(), String> {
        let (kb, base) = kb_with_gate(false)?;
        let gate = base.join(".writfold/gates/fetch.toml");
        let text = std::fs::read_to_string(&gate).map_err(|e| e.to_string())?;
        let text = text.replace("outputs = []\n", "");
        std::fs::write(&gate, text).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(base.join("inventory/assets")).map_err(|e| e.to_string())?;
        std::fs::write(base.join("a.rs"), "").map_err(|e| e.to_string())?;
        for args in [
            &["init", "-q"][..],
            &["add", "-A"],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-qm",
                "seed",
            ],
        ] {
            let git = std::process::Command::new("git")
                .args(args)
                .current_dir(&base)
                .status();
            assert!(git.map_err(|e| e.to_string())?.success());
        }
        let mut call = Call {
            net: false,
            shows: Vec::new(),
            commit: None,
            id: writfold_harness::id::CallId(1),
            agent: AgentId::MAIN,
            tool: "kb".into(),
            kind: Kind::Kb,
            subject: "checkpoint --new-run --project p --task t --note go".into(),
            args: String::new(),
        };
        let done = Tool::run(&kb, &call, &Allowed::none(), &mut |_| {});
        assert_eq!(done.status, Status::Ok, "{}", done.text);
        call.subject = "gate run fetch".into();
        let done = Tool::run(&kb, &call, &Allowed::none(), &mut |_| {});
        assert!(done.text.contains("declares no `outputs`"), "{}", done.text);
        assert!(done.text.contains("next: declare"), "{}", done.text);
        let mut free = Allowed::none();
        free.held.push(Want::new(Act::Run, At::Guarded, Vec::new()));
        let done = Tool::run(&kb, &call, &free, &mut |_| {});
        assert!(done.text.contains(UNDECLARED), "{}", done.text);
        Ok(())
    }

    /// The effect of a `kb` call is a read, so no line of it writes a file
    /// the model names (#1074), however the line is put.
    #[test]
    fn no_line_writes_a_file_the_model_names() -> Result<(), String> {
        let (mut kb, base) = kb_with_gate(false)?;
        // A KB that knows the record: the verb answers, and would write.
        kb.kb = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kb/basic");
        let out = base.join("out.json");
        std::fs::write(&out, "kept").map_err(|e| e.to_string())?;
        let at = out.display();
        for line in [
            format!("impact harbor-api --manifest {at}"),
            format!("impact harbor-api --manifest={at}"),
            format!("\"impact\" harbor-api '--manifest' \"{at}\""),
            format!("impact harbor-api --rel depends_on --manifest {at}"),
        ] {
            let call = Call {
                net: false,
                shows: Vec::new(),
                commit: None,
                id: writfold_harness::id::CallId(1),
                agent: AgentId::MAIN,
                tool: "kb".into(),
                kind: Kind::Kb,
                subject: line.clone(),
                args: String::new(),
            };
            let done = Tool::run(&kb, &call, &Allowed::none(), &mut |_| {});
            let now = std::fs::read_to_string(&out).map_err(|e| e.to_string())?;
            assert_eq!(now, "kept", "{line}: {}", done.text);
            assert!(done.text.contains("writes a file"), "{line}: {}", done.text);
        }
        let dated = format!("impact harbor-api --at HEAD --manifest {at}");
        assert!(kb.request(&dated, (AgentId::MAIN, 1), false).is_err());
        assert!(
            kb.request("impact harbor-api", (AgentId::MAIN, 1), false)
                .is_ok(),
            "the walk itself still answers"
        );
        Ok(())
    }

    #[test]
    fn only_a_gate_run_of_a_gate_that_declares_the_network_needs_it() -> Result<(), String> {
        let (kb, _base) = kb_with_gate(true)?;
        let main = AgentId::MAIN;
        assert!(kb.gate_needs_network(main, "gate run fetch"));
        assert!(kb.gate_needs_network(main, "gate run fetch --run r1"));
        assert!(!kb.gate_needs_network(main, "gate run other"));
        assert!(!kb.gate_needs_network(main, "gate status"));
        assert!(!kb.gate_needs_network(main, "find fetch"));
        assert!(!kb.gate_needs_network(main, "gate run \"fetch"));
        let (quiet, _other) = kb_with_gate(false)?;
        assert!(!quiet.gate_needs_network(main, "gate run fetch"));
        Ok(())
    }

    #[test]
    fn a_gate_has_the_network_only_when_it_is_held_and_granted_or_answered() {
        use writfold_harness::wants::Want;
        let held = |network: bool, agent: bool, answered: bool| {
            let mut grants = writfold_harness::engine::ROOT_GRANTS;
            grants.network = agent;
            let want = Want::new(Act::Reach, At::Beyond, Vec::new());
            super::network_approved(&Allowed {
                held: network.then_some(want).into_iter().collect(),
                dropped: Vec::new(),
                agent: grants,
                answered,
                open: false,
            })
        };
        assert!(!held(false, true, true), "no network among its effects");
        assert!(!held(true, false, false), "its agent has no network");
        assert!(held(true, false, true), "the operator's yes to this call");
        assert!(held(true, true, false), "the agent's own");
    }
}
