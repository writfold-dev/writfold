//! The ways past a guard (#249), as data: what each sets aside, who it is
//! for, what kind of passage it is, the command, and the file it leaves.
//! `guard check --json` shows a rule's relevant rows as `way_past`,
//! `guard status --ways` the whole table, and `docs/guide/hooks.md`
//! ("Past a guard") is checked against [`TABLE`]. The table decides
//! nothing: each way that sets an obligation aside is a passage `onRecord`
//! (law L, #241), and which facts a rule judges is `guard.decide`'s.
//!
//! A refusal's text does not use this table: a refused agent is still not
//! told a waive command.
use super::rules::Require;
use serde_json::{Value, json};

/// What a way is for, so a rule's requirements select their rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Run,
    Gate,
    Step,
    /// A done plan step that no longer holds (`plan.fresh`, #377).
    Fresh,
    Saw,
    /// Listed in the table, never offered for a rule's requirement.
    Nothing,
}

/// One way past a guard.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    /// What it sets aside, or the obligation it meets.
    pub of: &'static str,
    /// `agent` or `person`.
    pub actor: &'static str,
    /// `meet`, `waive`, `attest`, `set-aside`, `skip`, `repin`,
    /// `adopt`, `withdraw`, `close-incomplete`, `record`, `new-session` or
    /// `edit`.
    pub kind: &'static str,
    pub command: &'static str,
    /// The path pattern it leaves, relative to the KB unless it starts
    /// with `<git dir>`.
    pub record: &'static str,
    pub need: Need,
}

const fn way(
    of: &'static str,
    (actor, kind): (&'static str, &'static str),
    (command, record): (&'static str, &'static str),
    need: Need,
) -> Way {
    Way {
        of,
        actor,
        kind,
        command,
        record,
        need,
    }
}

const GATE: &str = "a gate that is open, stale, failed or unknown";
const STEP: &str = "a plan step that is not done";
const FRESH: &str = "a done plan step that no longer holds";

/// Every way, in the order the guide shows them.
pub const TABLE: [Way; 19] = [
    way(
        GATE,
        ("agent", "meet"),
        ("writfold kb gate run <id>", "runs/<run>/gates/<id>-*.json"),
        Need::Gate,
    ),
    way(
        GATE,
        ("person", "waive"),
        (
            "writfold kb gate waive <id> --reason TEXT --by WHO",
            "runs/<run>/statements/<id>-*.json",
        ),
        Need::Gate,
    ),
    way(
        GATE,
        ("person", "attest"),
        (
            "writfold kb gate attest <id> --statement TEXT --by WHO",
            "runs/<run>/statements/<id>-*.json",
        ),
        Need::Gate,
    ),
    way(
        "a receipt, statement or cover row that is invalid",
        ("person", "set-aside"),
        (
            "writfold kb gate set-aside FILE... --reason TEXT --by WHO",
            "runs/<run>/statements/set-aside-*.json",
        ),
        Need::Gate,
    ),
    way(
        "a session that is not whole",
        ("person", "new-session"),
        (
            "writfold kb checkpoint --note TEXT, then start a new session",
            "<git dir>/writfold/seen/<session>.seen",
        ),
        Need::Nothing,
    ),
    way(
        "no current run, or a closed one",
        ("agent", "meet"),
        (
            "writfold kb checkpoint --new-run --project P --task T --note TEXT",
            "runs/<run>/writfold-run.json",
        ),
        Need::Run,
    ),
    way(
        STEP,
        ("agent", "meet"),
        ("writfold kb plan advance", "runs/<run>/plan/done-*.json"),
        Need::Step,
    ),
    way(
        STEP,
        ("person", "skip"),
        (
            "writfold kb plan skip --reason TEXT --by WHO",
            "runs/<run>/plan/skip-*.json",
        ),
        Need::Step,
    ),
    way(
        "a plan step locked by a policy that has moved",
        ("person", "repin"),
        (
            "writfold kb plan repin --reason TEXT --by WHO",
            "runs/<run>/policy/pin-*.json",
        ),
        Need::Step,
    ),
    way(
        FRESH,
        ("agent", "meet"),
        ("writfold kb gate run <id>", "runs/<run>/gates/<id>-*.json"),
        Need::Fresh,
    ),
    way(
        FRESH,
        ("person", "adopt"),
        (
            "writfold kb plan repin --step S --premise ID --revision R --reason TEXT --by WHO",
            "runs/<run>/plan/adoptions/adopt-*.json",
        ),
        Need::Fresh,
    ),
    way(
        "a delivery check that is not met",
        ("person", "waive"),
        (
            "writfold kb deliver waive --check NAME --reason TEXT --by WHO",
            "runs/<run>/deliveries/<candidate>/statements/<check>-*.json",
        ),
        Need::Nothing,
    ),
    way(
        "a delivery candidate that is not meant",
        ("person", "withdraw"),
        (
            "writfold kb deliver withdraw --reason TEXT --by WHO",
            "runs/<run>/deliveries/<candidate>/statements/withdrawn-*.json",
        ),
        Need::Nothing,
    ),
    way(
        "a run's close_requires that is unmet",
        ("person", "close-incomplete"),
        (
            "writfold kb status <run> --set closed --incomplete --note TEXT",
            "runs/<run>/state/*.json",
        ),
        Need::Nothing,
    ),
    way(
        "a saw: requirement for a call another harness ran",
        ("person", "record"),
        (
            "writfold kb guard record --session ID (the call's flags)",
            "<git dir>/writfold/sessions/<session>.jsonl",
        ),
        Need::Saw,
    ),
    way(
        "a rule that matches what it should not",
        ("person", "edit"),
        (
            "edit .writfold/guards/<id>.toml",
            ".writfold/guards/<id>.toml",
        ),
        Need::Nothing,
    ),
    way(
        "a gate whose definition asks too much",
        ("person", "edit"),
        (
            "edit .writfold/gates/<id>.toml",
            ".writfold/gates/<id>.toml",
        ),
        Need::Gate,
    ),
    way(
        "a close_requires that asks too much",
        ("person", "edit"),
        ("edit .writfold/runs.toml", ".writfold/runs.toml"),
        Need::Nothing,
    ),
    way(
        "a rule to be watched before it refuses",
        ("person", "edit"),
        (
            "set mode = \"audit\" in the rule file",
            ".writfold/guards/<id>.toml",
        ),
        Need::Nothing,
    ),
];

/// The need a requirement has; `Nothing` when no way is offered for it.
fn need_of(require: &Require) -> Need {
    match require {
        Require::RunCurrent => Need::Run,
        Require::GatesMet | Require::Gate(_) => Need::Gate,
        Require::StepMet | Require::StepSettled => Need::Step,
        Require::PlanFresh => Need::Fresh,
        Require::Saw(..) => Need::Saw,
        Require::Published
        | Require::Never
        | Require::Prepared(_)
        | Require::DeliveryReady(_)
        | Require::RecordSettled(_)
        | Require::SitesWhole
        | Require::ClosedWhenDone
        | Require::CheckpointFresh => Need::Nothing,
    }
}

fn json_of(w: &Way) -> Value {
    json!({"for": w.of, "actor": w.actor, "kind": w.kind,
        "command": w.command, "record": w.record})
}

/// The table, as `guard status --ways --json` shows it.
pub fn table_json() -> Value {
    json!({"writfold_ways": 1, "ways": TABLE.iter().map(json_of).collect::<Vec<_>>()})
}

/// The table, one line per way.
pub fn table_text() -> String {
    let mut out = String::new();
    for w in &TABLE {
        out.push_str(&format!(
            "{} [{}] {}: {} -> {}\n",
            w.actor, w.kind, w.of, w.command, w.record
        ));
    }
    out.push_str("# note: a table of ways, not a decision: a guard does not read it\n");
    out
}

/// The rows relevant to a rule's requirements, each once: a rule that
/// requires nothing a way is offered for gets none.
pub fn for_requirements(require: &[Require]) -> Vec<Value> {
    let needs: Vec<Need> = require.iter().map(need_of).collect();
    TABLE
        .iter()
        .filter(|w| w.need != Need::Nothing && needs.contains(&w.need))
        .map(json_of)
        .collect()
}

/// The guide's table rows, one `|` line per way.
pub fn guide_rows() -> Vec<String> {
    TABLE
        .iter()
        .map(|w| {
            format!(
                "| {} | {} | {} | `{}` | `{}` |",
                w.of, w.actor, w.kind, w.command, w.record
            )
        })
        .collect()
}
