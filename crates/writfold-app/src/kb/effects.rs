//! What each `writfold kb` verb and flag form writes (#230): one row per
//! form, read by `tests/kb_effects.rs`, which prints `EFFECT_COVERAGE`
//! (every form `kb help` lists has a row), runs each `never` row's example
//! on a fixture clone and checks that `HEAD` and `git status` are
//! unchanged, and checks the table in docs/guide/kb-layout.md equals this
//! one. A verb added later adds its row in the same commit.
//!
//! Columns, separated by ` | `:
//!
//! - the form, as `kb help` names it;
//! - tracked files written: `never`, `always`, `with <flag>`, or
//!   `the file named` (a path the caller gives);
//! - local state under the KB's Git directory (the derived index, marks,
//!   pointers, the session ledger, logs): `index`, `yes` or `no`;
//! - what it runs besides Git: `no`, `checkers` (declared `checked`
//!   kinds), `gate command`, `script gates`;
//! - the example the conformance test runs (`never` rows), or `-` with
//!   the reason it is declared out.
//!
//! No form uses the network: Git never fetches, and checkers are the
//! team's own programs.

pub const EFFECTS: &str = "\
brief | never | index | no | brief harbor
context | never | index | no | context harbor-api
why | never | index | no | why harbor-api
status | never | index | no | status harbor-api
status --set | always | index | no | - a write by design: it records the state
find | never | index | no | find flush
find --where | never | index | no | find --where state:active
find --each | never | index | no | find --each flush stall
find --eval | never | index | no | find --eval
path | never | index | no | path harbor-api harbor-db
impact | never | index | no | impact harbor-api
impact --manifest | the file named | index | no | - writes the file the caller names, which a scope gate retains
uses | never | index | no | uses harbor-api
timeline | never | index | no | timeline harbor-api
stale | never | index | checkers | stale
stale --record | with --record | index | checkers | - a write by design: .writfold/checks/
repos | never | index | no | repos
index status | never | index | no | index status
index rebuild | never | index | no | index rebuild
index verify | never | index | no | index verify
index check | never | index | no | index check
check | never | index | checkers | check
export | never | index | no | export
init | always | no | no | - a write by design: it makes a KB
init --dry-run | never | no | no | init --dry-run
migrate | always | yes | no | - a write by design: writes .writfold/kb.toml and updates sidecars
migrate --dry-run | never | no | no | migrate --dry-run
sync | always | yes | no | - a write by design: fetches, merges and pushes the KB
policy | never | index | no | policy
policy --paths | never | index | no | policy --paths unit
policy --use | never | index | no | policy --use
vocab | never | index | no | vocab
vocab --check | never | index | no | vocab --check
vocab check | never | index | no | vocab check
vocab check --since | never | index | no | vocab check --since HEAD
vocab next | never | index | no | vocab next harbor-api
vocab fmt | always | no | no | - a write by design: formats .writfold/vocabulary/*.vocab
vocab fmt --check | never | no | no | vocab fmt --check
vocab fmt --stdout | never | no | no | vocab fmt --stdout
lint | never | no | no | lint
agent inspect | never | index | no | agent inspect reviewer
agent prepare | always | index | no | - a write by design: an invocation record and the package
runs | never | index | no | runs
runs --idle | never | index | no | runs --idle 7d
delta --mark | never | yes | no | delta --mark effects
delta --since-mark | never | yes | no | delta --since-mark effects
delta --since | never | index | no | delta --since HEAD
delta --since --where | never | index | no | delta --since HEAD --where state:active
resume | never | index | no | resume
resume --here | never | yes | no | resume --here
resume --packet | never | index | no | resume --packet
guard status | never | index | no | guard status
guard check | never | index | no | guard check shell ls
guard record | never | yes | no | guard record shell ls --session effects
guard log | never | yes | no | guard log
guard selftest | never | no | no | guard selftest
checkpoint | always | yes | no | - a write by design: the run's checkpoint
record ticket | always | index | no | - a write by design: a record
record decision | always | index | no | - a write by design: a record
record link | always | index | no | - a write by design: a record
record asset | always | index | no | - a write by design: a record
record investigation | always | index | no | - a write by design: a record
cite make | never | no | checkers | cite make demo-service src/lib.rs 1-1
observe | always | index | no | - a write by design: an observation in the run
snapshots check | never | no | no | snapshots check --store missing --report r.json --owed o.txt
snapshots check --out | the file named | no | no | - writes check.json at the path the caller names, which a crawl gate retains
checker list | never | no | checkers | checker list
propose | with --tracked | yes | no | propose ticket HBR-900 --title Effects --session effects
proposals list | never | yes | no | proposals list
proposals show | never | yes | no | proposals show p1
proposals accept | always | yes | no | - a write by design: it replays a record call
proposals drop | with --tracked | yes | no | proposals drop p1
report draft | never | yes | no | report draft --about harness --kind bug --title t --expected e --got g
reports list | never | yes | no | reports list
reports show | never | yes | no | reports show 6fd127da8bd32979
reports drop | never | yes | no | reports drop 6fd127da8bd32979
reports sent | never | yes | no | reports sent 6fd127da8bd32979 --ref x
gate run | always | index | gate command | - a write by design: a receipt in the run
gate status | never | index | no | gate status
gate verify | never | index | gate command | - needs a receipt; it re-runs the recorded argv in a scratch work tree
gate attest | always | index | no | - a write by design: a statement
gate waive | always | index | no | - a write by design: a waiver
gate set-aside | always | index | no | - a write by design: a set-aside statement
gate cover | always | index | no | - a write by design: a cover row
gate lines | never | index | no | gate lines
deliver modes | never | index | no | deliver modes
deliver prepare | always | index | no | - a write by design: a candidate
deliver check | always | index | script gates | - a write by design: payload.md and a check receipt
deliver attest | always | index | no | - a write by design: a statement
deliver waive | always | index | no | - a write by design: a waiver
deliver withdraw | always | index | no | - a write by design: a withdrawal
deliver payload | never | index | no | deliver payload
deliver posted | always | index | no | - a write by design: a posted statement
deliver match | never | index | no | deliver match --from README.md
deliver status | never | index | no | deliver status
handoff check | never | index | no | handoff check --policy HEAD --candidate HEAD
handoff receive | always | index | gate command | - a write by design: the receiver's run and its receipts
catalog diff | never | index | no | catalog diff assets
catalog check | never | index | no | catalog check
plan set | always | index | no | - a write by design: the run graph
plan use | always | index | no | - a write by design: the run graph
plan status | never | index | no | plan status
plan revise | always | index | no | - a write by design: the run graph
plan compare | never | no | no | plan compare fix#1/converge --gate unit --round 3 --run run-example --at HEAD
plan again | always | index | no | - a write by design: the run graph
plan advance | always | index | no | - a write by design: the run graph
plan skip | always | index | no | - a write by design: the run graph
plan repin | always | index | no | - a write by design: the run's pin, or a premise adoption
hook session-start | never | yes | no | hook session-start
hook user-prompt-submit | never | yes | no | hook user-prompt-submit
hook pre-compact | never | yes | no | hook pre-compact
hook post-compact | never | yes | no | hook post-compact
hook stop | never | yes | no | hook stop
hook session-end | never | yes | no | hook session-end
hook pre-tool-use | never | yes | no | hook pre-tool-use
hook post-tool-use | never | yes | no | hook post-tool-use
hook post-tool-use-failure | never | yes | no | hook post-tool-use-failure
hook subagent-start | never | yes | no | hook subagent-start
hook subagent-stop | never | yes | no | hook subagent-stop";

/// One row of [`EFFECTS`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect<'a> {
    pub form: &'a str,
    pub tracked: &'a str,
    pub local: &'a str,
    pub runs: &'a str,
    /// The arguments the conformance test runs, when it runs the form.
    pub example: Option<&'a str>,
    /// Why the form is declared out of the conformance test.
    pub out: Option<&'a str>,
}

/// Every row of [`EFFECTS`]; `None` for a row that does not have five
/// columns.
pub fn rows() -> Option<Vec<Effect<'static>>> {
    EFFECTS
        .lines()
        .map(|line| {
            let cols: Vec<&str> = line.split(" | ").collect();
            let [form, tracked, local, runs, last] = cols.as_slice() else {
                return None;
            };
            let out = last.strip_prefix("- ");
            Some(Effect {
                form,
                tracked,
                local,
                runs,
                example: out.is_none().then_some(*last),
                out,
            })
        })
        .collect()
}

/// The guide's table: one Markdown row per form.
pub fn table() -> String {
    let mut out = String::from(
        "| Form | Tracked files | Local state | Runs | Held by |\n|---|---|---|---|---|\n",
    );
    for e in rows().unwrap_or_default() {
        let held = match (e.example, e.out) {
            (Some(x), _) => format!("`writfold kb {x}` leaves `HEAD` and `git status` unchanged"),
            (None, Some(why)) => format!("declared out: {why}"),
            (None, None) => String::new(),
        };
        out.push_str(&format!(
            "| `{}` | {} | {} | {} | {held} |\n",
            e.form, e.tracked, e.local, e.runs
        ));
    }
    out
}
