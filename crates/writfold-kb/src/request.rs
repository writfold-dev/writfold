//! The typed verb and the request that carries it.
use crate::place::Place;
use crate::{
    agents, catalog, deliver, delta, gate, guard, init, plan, proposal, report, stale, store,
    verbs, write,
};
use std::path::PathBuf;

mod offer;
pub use offer::{Author, Hold, Named, Offer, SHELL, Withheld, withheld_line};

/// `policy`, `policy --use`, and `policy --paths GATE`.
#[derive(Clone, Debug)]
pub enum PolicyVerb {
    Show,
    Use,
    Paths { gate: String },
}

/// One verb with its arguments.
#[derive(Clone, Debug)]
pub enum Verb {
    Brief {
        project: Option<String>,
        all: bool,
    },
    Context {
        target: String,
        depth: usize,
    },
    /// `context|impact … --rel R[,R]`: the inner verb's walk, following
    /// only those relations by their exact names (#312).
    Narrowed {
        rels: Vec<String>,
        verb: Box<Verb>,
    },
    /// `path A B [--rel R,…] [--direction …] [--depth N]` (#312).
    Path {
        from: String,
        to: String,
        rels: Vec<String>,
        direction: verbs::impact::Direction,
        depth: usize,
    },
    /// `vocab next ID [--run ID] [--repo DIR]`: the changes a record may
    /// take now (#313).
    VocabNext {
        id: String,
        run: Option<String>,
        repo: Option<PathBuf>,
    },
    Why {
        text: String,
        sections: Vec<String>,
    },
    /// `<verb> … --at COMMIT`: a read verb answered from the KB as it was
    /// at that commit ([`crate::at`], #43).
    At {
        commit: String,
        verb: Box<Verb>,
    },
    Stale {
        scope: Option<String>,
        offline: bool,
        cached: bool,
    },
    /// `stale [<project>|<path>] --record`: `stale`, then what the checkers
    /// said written to check receipts.
    StaleRecord {
        scope: Option<String>,
    },
    Find {
        text: String,
        filter: verbs::find::Filter,
        signatures: bool,
    },
    /// `find --where EXPR`: the asset records an expression holds of
    /// ([`crate::matching`], #311).
    FindWhere {
        expr: String,
        /// `--expect none|some`: judge the scan as a guardrail (#317).
        want: Option<writfold_core::query::Expect>,
    },
    /// `find --each Q…`: each query answered as `find` answers it, in one
    /// process: a `query` row, then that query's rows.
    FindEach {
        texts: Vec<String>,
        filter: verbs::find::Filter,
        signatures: bool,
    },
    /// `runs --idle AGE`: open runs whose last recorded write is older
    /// than `age` seconds (`age_text` as given).
    RunsIdle {
        age: i64,
        age_text: String,
        project: Option<String>,
        plan: bool,
    },
    /// `delta --mark NAME | --since-mark NAME | --since REV`.
    Delta(delta::DeltaVerb),
    /// `find --eval [FILE]`: the query file (absolute), else
    /// `.writfold/queries.jsonl`.
    FindEval {
        file: Option<PathBuf>,
    },
    Status {
        target: String,
    },
    Impact {
        target: String,
        depth: usize,
        direction: verbs::impact::Direction,
        inferred: bool,
        /// `--manifest FILE` (#155).
        manifest: Option<PathBuf>,
    },
    Uses {
        target: String,
    },
    Timeline {
        target: String,
    },
    IndexStatus,
    IndexRebuild,
    IndexVerify,
    /// `index check` (#1209): compare with a derivation, tokenizing nothing.
    IndexCheck,
    Runs {
        open: bool,
        project: Option<String>,
        plan: bool,
        /// `--key K` (#244): only the runs that carry this key.
        key: Option<String>,
    },
    /// `repos [--missing|--need-blobs]`: the cited repositories and their
    /// local clones, or the blobs partial clones lack (#215).
    Repos {
        missing: bool,
        need_blobs: bool,
    },
    Resume {
        run: Option<String>,
    },
    /// `resume [<run>] --packet`: the run's rows a fresh session needs,
    /// required ones first, cut to the budget, and whether nothing
    /// required was left out ([`verbs::runs::packet`]).
    Packet {
        run: Option<String>,
    },
    /// `resume <run> --here`: make the run the seat's current run (local
    /// pointers only, [`seat`]), then show it as `resume` does.
    Attach {
        run: String,
    },
    /// A write verb (`checkpoint`, `record`, `status --set`, `cite make`).
    Write(write::Write),
    /// `gate run|status|verify|lines`.
    Gate(gate::GateVerb),
    /// `guard status`: rules judged for the current run, as if matched.
    Guard(guard::GuardVerb),
    /// `deliver prepare|check|attest|waive|status` (G2; nothing is sent).
    Deliver(deliver::DeliverVerb),
    /// `plan set|use|status|advance|skip` (the run graph).
    Plan(plan::PlanVerb),
    /// `propose …` and `proposals list|show|accept|drop` (the local queue).
    Proposal(proposal::ProposalVerb),
    /// `report draft` and `reports list|show|drop|sent` (#878); none of them
    /// sends.
    Report(report::ReportVerb),
    /// `check [<project>|<path>]`: the existing checks composed.
    /// `lint [PATH…] [--repo DIR] [--deny-warnings] [--records [--rename [--write]]]`:
    /// the files a person writes, every fault reported ([`defs::lint`]).
    Lint {
        paths: Vec<PathBuf>,
        repo: Option<PathBuf>,
        deny_warnings: bool,
        /// `--records`: the records' front matter, JSON and citation
        /// tokens instead of the definition files.
        records: bool,
        /// `--records --rename [--write]` (#1757): `Some(false)` prints `git mv`,
        /// `Some(true)` renames non-clobbering targets on disk.
        rename: Option<bool>,
    },
    Check {
        scope: Option<String>,
    },
    /// `checker list` and `cite make --kind <kind> key=value …`.
    Checker(stale::checker::verb::CheckerVerb),
    /// `init [DIR] [--example NAME] [--dry-run]`: the one verb that needs
    /// no KB.
    Init(init::Init),
    /// `migrate [--dry-run]`: migrate an existing KB once (#1783).
    Migrate {
        dry_run: bool,
    },
    /// `sync [--quiet] [--publish COMMIT]`: fetch, merge and push the KB (#1778).
    Sync(crate::sync::SyncOptions),
    /// `policy`, `policy --use`, `policy --paths GATE`.
    Policy(PolicyVerb),
    /// `snapshots check`: judge a crawl hand-in against an owed list and a committed store (#1621).
    Snapshots(store::snapshots_check::SnapshotsVerb),
    /// `handoff check --policy REV --candidate REV [--run ID] [--repo DIR]`:
    /// the operator's required gates at the policy revision, judged on the
    /// candidate from the run's receipts (#57).
    Handoff {
        policy: String,
        candidate: String,
        run: Option<String>,
        repo: Option<PathBuf>,
        /// The base the receiver measures from (#507).
        base: Option<String>,
    },
    /// `handoff receive --protected REF --old OLD --candidate NEW …`: the receiver in
    /// one process, which runs the policy's gates itself (#376).
    HandoffReceive(crate::handoff::receive::Receive),
    /// `catalog diff|check`: asset catalogs as reviewable patches (#86).
    Catalog(catalog::CatalogVerb),
    /// `agent inspect|prepare` ([`agents`]).
    Agent(agents::AgentVerb),
    /// `vocab` and `vocab check [--rule NAME]`: the vocabulary a team declares,
    /// and every asset, relationship and rule judged against it (#276, #1759).
    Vocab {
        check: bool,
        rule: Option<String>,
    },
    /// `vocab fmt [--stdout | --check | --toml]`: format `.vocab` files or
    /// convert a legacy TOML vocabulary to `.vocab` (#1761, #1815).
    VocabFmt {
        stdout: bool,
        check: bool,
        toml: bool,
    },
    /// `vocab check --since REV`: `vocab check`, and the state words that
    /// left their table since REV (#278).
    VocabSince {
        since: String,
    },
}

/// One invocation.
#[derive(Clone, Debug)]
pub struct Request {
    pub verb: Verb,
    pub kb: Option<PathBuf>,
    pub cwd: PathBuf,
    pub budget: usize,
    pub cursor: Option<String>,
    pub json: bool,
    /// Seconds since the epoch; `None` reads the clock.
    pub now: Option<i64>,
    /// Called after each step of the write protocol; fault tests stop the
    /// process there. Production passes [`write::no_probe`].
    pub probe: write::Probe,
    /// Who starts a gate's command and what that door allows (#456).
    pub contain: crate::gate::contain::Contain,
}

impl Request {
    /// What the modules below the dispatch take of this request.
    pub fn place(&self) -> Place {
        Place {
            kb: self.kb.clone(),
            cwd: self.cwd.clone(),
            budget: self.budget,
            cursor: self.cursor.clone(),
            json: self.json,
            now: self.now,
        }
    }
}
