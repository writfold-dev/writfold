//! `kb VERB ...`: one Core verb line, parsed by `writfold-app` and run in
//! process. Core's own output, trailer included, passes through unchanged;
//! the harness's trailer repeats its coverage, and an answer that says
//! required information is missing (exit 2) is a gap, not a failed call.
//! The line is split into words as a shell would for plain quoting: text
//! in single or double quotes is one word, so `find "timeout default"`
//! is one query; a quote left open is refused, never guessed at.
mod author;
mod claimed;
pub(crate) mod line;
mod named;
mod note;
mod ran;
pub(crate) mod reads;
mod undeclared;

use super::failed;
pub(crate) use crate::quoted::words;
pub use author::Names;
use std::path::PathBuf;
use writfold_harness::tool::{Allowed, Call, Coverage, Kind, Outcome, Tool};
use writfold_harness::wants::{Act, At, Places, Want, Wants};
use writfold_harness::{claim::Claims, id::AgentId};
use writfold_kb::Request;
use writfold_kb::stale::checker::Checkers;

/// The first words whose reading forms `/kb` alone lists.
pub const KB_VERBS: [&str; 25] = [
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
    "cite",
    "vocab",
    "policy",
    "agent",
    "checker",
    "proposals",
    "deliver",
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
    /// The children's names, for who a statement is by (#1714).
    pub names: Names,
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

/// Whether a gate may have the network it declares: the network is held for
/// this call (`authority::permit` already enforces that a child without the
/// network passes only by an answer to that call, #1353).
pub(crate) fn network_approved(granted: &Allowed) -> bool {
    granted.holds(Act::Reach, At::Beyond)
}

impl Kb {
    /// The line of an agent's call, read: its statements are `by`'s, and a
    /// request names the session's KB and its own door.
    fn request(
        &self,
        line: &str,
        (agent, call): (writfold_harness::id::AgentId, u64),
        by: &str,
    ) -> Result<line::Line, String> {
        let cwd = self.trees.root(agent, &self.cwd)?;
        let mut read = match line::read(&words(line)?, cwd, by) {
            Ok(read) => read,
            Err(line::Unread::Help(why) | line::Unread::Not(why)) => return Err(why),
        };
        if let line::Line::Core { request, .. } = &mut read {
            request.kb = Some(self.kb.clone());
            // A gate's command through the agent is contained or not run (#456).
            request.contain = writfold_kb::gate::contain::Contain {
                door: writfold_kb::gate::contain::Door::Agent,
                tools: self.roots.now().tools(),
                // Set once the call holds what it claims.
                approved: false,
                by: Some(format!("{}:{call}", self.session)),
                stop: None,
                // A call says what it holds; the operator's look is no call.
                checkers: Checkers::Free,
                undeclared: Default::default(),
                allow_secret_shape: request.contain.allow_secret_shape,
                witness: request.contain.witness.clone(),
            };
        }
        Ok(read)
    }

    /// `flow show`, over the session's KB.
    fn flow(&self, mut args: Vec<String>) -> (String, u8) {
        args.insert(0, "flow".into());
        args.extend(["--kb".into(), self.kb.display().to_string()]);
        let out = writfold_app::kb::main(&args, self.cwd.clone());
        (format!("{}{}", out.stdout, out.stderr), out.code)
    }
}

impl Kb {
    /// The operator's `/kb` (#857, #1847): reads or operator-typed statements
    /// from the closed author table, stamped with `Witness::Typed`.
    pub fn look(&self, line: &str) -> Result<(String, u8), String> {
        let call = (writfold_harness::id::AgentId::MAIN, u64::MAX);
        let shell = || {
            format!(
                "/kb only reads and files operator statements: run `writfold kb {line}` in a shell"
            )
        };
        match self.request(line, call, "operator")? {
            line::Line::Flow { args, .. } => Ok(self.flow(args)),
            line::Line::Core { mut request, .. }
                if reads::reads(&request.verb) || is_operator_typed(&request.verb) =>
            {
                if !reads::reads(&request.verb) {
                    request.contain.witness = Some(writfold_kb::workspace::HostWitness {
                        witness: writfold_core::author::Witness::Typed,
                        session: None,
                        agent: None,
                        model: None,
                    });
                }
                let out = writfold_kb::run_as(&request, Some(&self.session))
                    .map_err(|error| format!("kb: {error}"))?;
                Ok((out.text, out.exit))
            }
            line::Line::Core { .. } => Err(shell()),
        }
    }
}

/// Verbs the operator may file directly via `/kb` with `Witness::Typed` (#1847).
fn is_operator_typed(verb: &writfold_kb::Verb) -> bool {
    use writfold_kb::{
        Verb, deliver::DeliverVerb, gate::GateVerb, plan::PlanVerb, proposal::ProposalVerb,
        write::Write,
    };
    matches!(
        verb,
        Verb::Gate(
            GateVerb::Say(_) | GateVerb::Cover(_) | GateVerb::CoverBatch(_) | GateVerb::SetAside(_)
        ) | Verb::Deliver(
            DeliverVerb::Say { .. } | DeliverVerb::Withdraw { .. } | DeliverVerb::Posted { .. }
        ) | Verb::Plan(PlanVerb::Skip { .. } | PlanVerb::Repin { .. } | PlanVerb::Revise { .. })
            | Verb::Write(Write::SetStatus(_))
            | Verb::Proposal(ProposalVerb::Accept { .. } | ProposalVerb::Drop { .. })
            | Verb::Sync(writfold_kb::sync::SyncOptions {
                allow_push: true,
                ..
            })
    )
}

impl Tool for Kb {
    fn name(&self) -> &'static str {
        "kb"
    }

    fn kind(&self) -> Kind {
        Kind::Kb
    }

    fn effects(&self, agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
        let cwd = self.trees.root(agent, &self.cwd)?;
        let words = words(&want.subject)?;
        let read = line::judged(&words, cwd.clone()).ok();
        let does = match &read {
            Some(read) => reads::does_of(read),
            None => reads::does(&want.subject),
        };
        let mut wants = self.wants(want, does)?;
        for file in read.iter().flat_map(|read| self.named(read, &cwd)) {
            let file = file.to_string_lossy();
            places.barred(agent, &file).map_or(Ok(()), Err)?;
            let (at, name) = places.reading(agent, &file);
            wants.must.push(Want::new(Act::Read, at, name));
        }
        Ok(wants)
    }

    fn cancel(&self, call: &Call) {
        self.stops.stop(call.id);
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        // One reading of the line: what is claimed is what runs.
        let by = self.names.author(call);
        let cwd = self.trees.root(call.agent, &self.cwd);
        let read = cwd.and_then(|cwd| {
            let read = self.request(&call.subject, (call.agent, call.id.0), &by)?;
            Ok((read, cwd))
        });
        let (read, cwd) = match read {
            Ok(read) => read,
            Err(why) => return ran::refused(why, progress),
        };
        let files = self.named(&read, &cwd);
        let does = reads::does_of(&read);
        let operator_answered = claims.answered && !claims.open;
        match self.claimed(call, claims, (does, &files)) {
            Ok(held) => self.verb(call, (read, held, operator_answered), progress),
            Err(why) => failed(why),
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
    use super::undeclared::UNDECLARED;
    use super::*;
    use writfold_harness::id::AgentId;
    use writfold_harness::tool::Status;
    use writfold_harness::wants::Want;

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
            names: Default::default(),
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
        let done = crate::tools::done(&kb, &call);
        assert_eq!(done.status, Status::Ok, "{}", done.text);
        call.subject = "gate run fetch".into();
        let done = crate::tools::done(&kb, &call);
        assert!(done.text.contains("declares no `outputs`"), "{}", done.text);
        assert!(done.text.contains("next: declare"), "{}", done.text);
        let mut free = Allowed::host(Vec::new());
        free.held.push(Want::new(Act::Run, At::Guarded, Vec::new()));
        let done = crate::tools::tried(&kb, &call, &free, &mut |_| {});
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
            let done = crate::tools::done(&kb, &call);
            let now = std::fs::read_to_string(&out).map_err(|e| e.to_string())?;
            assert_eq!(now, "kept", "{line}: {}", done.text);
            assert!(done.text.contains("writes a file"), "{line}: {}", done.text);
        }
        let dated = format!("impact harbor-api --at HEAD --manifest {at}");
        assert!(kb.request(&dated, (AgentId::MAIN, 1), "model:t").is_err());
        assert!(
            kb.request("impact harbor-api", (AgentId::MAIN, 1), "model:t")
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
    fn a_gate_has_the_network_only_when_it_is_held() {
        use writfold_harness::wants::Want;
        let held = |network: bool| {
            let want = Want::new(Act::Reach, At::Beyond, Vec::new());
            super::network_approved(&Allowed {
                held: network.then_some(want).into_iter().collect(),
                dropped: Vec::new(),
                may_write: true,
                answered: false,
                open: false,
                unasked: Vec::new(),
                judge: Default::default(),
            })
        };
        assert!(!held(false), "no network among its effects");
        assert!(held(true), "network held by the permit");
    }
}
