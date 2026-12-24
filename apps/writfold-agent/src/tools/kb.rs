//! `kb VERB ...`: one Core verb line, parsed by `writfold-app` and run in
//! process. Core's own output, trailer included, passes through unchanged;
//! the harness's trailer repeats its coverage, and an answer that says
//! required information is missing (exit 2) is a gap, not a failed call.
//! The line is split into words as a shell would for plain quoting: text
//! in single or double quotes is one word, so `find "timeout default"`
//! is one query; a quote left open is refused, never guessed at.
use super::failed;
use std::path::PathBuf;
use writfold_harness::event::Wanted;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Rights, Status, Tool};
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
    /// Calls whose network the operator approved for a gate that declares
    /// it: each is spent by the run it clears.
    pub approvals: std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<u64>>>,
    /// Esc ends a gate's command as it ends a `run` (#871).
    pub stops: std::sync::Arc<super::run::stops::Stops>,
    /// The caller's rights for each call about to run (#1202): a gate gets
    /// the network only for an agent that has it, or on the operator's yes.
    pub given: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<u64, Rights>>>,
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

/// The words of one verb line: split at blanks, except inside single or
/// double quotes, which are removed. No escapes and no expansion.
pub fn words(line: &str) -> Result<Vec<String>, String> {
    let (mut out, mut word, mut open, mut quote) = (Vec::new(), String::new(), false, None);
    for ch in line.chars() {
        match quote {
            Some(mark) if ch == mark => quote = None,
            Some(_) => word.push(ch),
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                open = true;
            }
            None if ch.is_whitespace() => {
                if open {
                    out.push(std::mem::take(&mut word));
                }
                open = false;
            }
            None => {
                word.push(ch);
                open = true;
            }
        }
    }
    if quote.is_some() {
        return Err("kb: a quote is left open; close it and send the line again".into());
    }
    if open {
        out.push(word);
    }
    Ok(out)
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

impl Kb {
    /// Whether the verb line runs a gate whose definition declares the
    /// network, or re-runs a receipt that recorded it (#456), read in the agent's own tree. The harness journals
    /// the answer with the call.
    pub fn gate_needs_network(&self, agent: writfold_harness::id::AgentId, line: &str) -> bool {
        let Ok(words) = words(line) else {
            return false;
        };
        let (Some("gate"), Some(verb), Some(given)) = (
            words.first().map(String::as_str),
            words.get(1).map(String::as_str),
            words.get(2),
        ) else {
            return false;
        };
        let Ok(cwd) = self.trees.root(agent, &self.cwd) else {
            return false;
        };
        match verb {
            "run" => writfold_kb::gate::contain::declares_network(&self.kb, &cwd, given),
            "verify" => writfold_kb::gate::contain::receipt_declares_network(&self.kb, &cwd, given),
            _ => false,
        }
    }

    /// The operator approved this exact call's network.
    fn approve_call(&self, call: &Call) {
        if let Ok(mut held) = self.approvals.lock() {
            held.insert(call.id.0);
        }
    }

    /// Whether `call`'s gate may have the network it declares: cleared, and
    /// its agent holds the network or the operator said yes to this call.
    pub(crate) fn network_approved(&self, call: u64) -> bool {
        let rights = (self.given.lock().ok()).and_then(|mut given| given.remove(&call));
        let cleared = (self.approvals.lock()).is_ok_and(|mut held| held.remove(&call));
        cleared && rights.is_some_and(|r| r.answered || r.held.network)
    }

    fn request(
        &self,
        line: &str,
        (agent, call): (writfold_harness::id::AgentId, u64),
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
            approved: self.network_approved(call),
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
        let request = self.request(line, (writfold_harness::id::AgentId::MAIN, u64::MAX))?;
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

impl Tool for Kb {
    fn name(&self) -> &'static str {
        "kb"
    }

    fn kind(&self) -> Kind {
        Kind::Kb
    }

    fn effects(&self, _: AgentId, want: &Wanted, _: &dyn Places) -> Result<Wants, String> {
        crate::effects::kb(want)
    }

    fn approve(&self, call: &Call) {
        self.approve_call(call);
    }

    fn rights(&self, call: &Call, rights: Rights) {
        if let Ok(mut given) = self.given.lock() {
            given.insert(call.id.0, rights);
        }
    }

    fn cancel(&self, call: &Call) {
        self.stops.stop(call.id);
    }

    fn run(&self, call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        let mut request = match self.request(&call.subject, (call.agent, call.id.0)) {
            Ok(request) => request,
            Err(why) => return failed(why),
        };
        request.contain.stop = Some(self.stops.flag(call.id, call.agent));
        let ran = writfold_kb::run_as(&request, Some(&self.session));
        self.stops.done(call.id);
        let out = match ran {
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
            given: Default::default(),
            kb: base.to_path_buf(),
            cwd: base.to_path_buf(),
            session: "s".into(),
            roots: Default::default(),
            approvals: Default::default(),
            stops: Default::default(),
            trees: Default::default(),
        };
        Ok((kb, base))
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
            let done = Tool::run(&kb, &call, &mut |_| {});
            let now = std::fs::read_to_string(&out).map_err(|e| e.to_string())?;
            assert_eq!(now, "kept", "{line}: {}", done.text);
            assert!(done.text.contains("writes a file"), "{line}: {}", done.text);
        }
        let dated = format!("impact harbor-api --at HEAD --manifest {at}");
        assert!(kb.request(&dated, (AgentId::MAIN, 1)).is_err());
        assert!(
            kb.request("impact harbor-api", (AgentId::MAIN, 1)).is_ok(),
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
    fn the_operators_approval_of_a_call_is_spent_by_the_run_it_clears() -> Result<(), String> {
        use writfold_harness::{id::CallId, tool::Tool};
        let (kb, _base) = kb_with_gate(true)?;
        let call = Call {
            id: CallId(7),
            agent: AgentId::MAIN,
            tool: "kb".into(),
            kind: Kind::Kb,
            subject: "gate run fetch".into(),
            args: String::new(),
            net: true,
            shows: Vec::new(),
            commit: None,
        };
        let asked = |kb: &Kb| -> Result<bool, String> {
            Ok(kb
                .request(&call.subject, (call.agent, call.id.0))?
                .contain
                .approved)
        };
        assert!(!asked(&kb)?, "no approval was given");
        let given = |network: bool, answered: bool| {
            let mut held = writfold_harness::engine::ROOT_GRANTS;
            held.network = network;
            let open = false;
            kb.rights(
                &call,
                Rights {
                    held,
                    answered,
                    open,
                },
            );
            kb.approve(&call);
        };
        kb.approve(&call);
        assert!(!asked(&kb)?, "no rights were given");
        given(false, false);
        assert!(!asked(&kb)?, "cleared, and its agent has no network");
        given(false, true);
        assert!(asked(&kb)?, "the operator's yes to this call");
        given(true, false);
        assert!(asked(&kb)?, "the approved call is approved");
        assert!(!asked(&kb)?, "an approval is spent once");
        Ok(())
    }
}
