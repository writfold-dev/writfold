//! `def.unreferenced` (RFC 2026-12-19-wired-and-used): a declared tool,
//! skill, agent profile, gate or delivery mode that no chain of names
//! leads to from something a site or a person starts from: a guard rule,
//! a plan template, the run policy, `handoff.toml`, the delivery guard's
//! routes, or a definition with `called_by = "person"`. Read from the
//! definition graph, so it agrees with `ref.undefined`; "nothing names it"
//! is said through `account::search`, only when every file that could
//! have named it was read. A reference in instruction text counts. A
//! warning; it reads definitions only.
use super::graph::{Graph, NodeKind};
use super::lint::File;
use super::{Sink, graph_edges::words};
use writfold_core::account::search;
use writfold_core::diag::{Report, Severity};
use writfold_core::guard::Fact;

/// What `kb lint` found: the warnings, and the note when it could not judge.
pub struct Found {
    pub report: Report,
    pub note: Option<String>,
}

/// The five kinds the warning is about.
const KINDS: [NodeKind; 5] = [
    NodeKind::Tool,
    NodeKind::Skill,
    NodeKind::Agent,
    NodeKind::Gate,
    NodeKind::Mode,
];

/// `a gate`, `an agent profile`, `a delivery mode`.
fn noun(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Tool => "tool",
        NodeKind::Skill => "skill",
        NodeKind::Agent => "agent profile",
        NodeKind::Gate => "gate",
        _ => "delivery mode",
    }
}

/// The kinds of thing that could have named one.
fn namers(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Tool => "the `tools` of a skill or a profile",
        NodeKind::Skill => {
            "saw:skill:<id> in a rule, the `skills` of a profile, or instruction text"
        }
        NodeKind::Agent => {
            "invocation.prepared:<id> or a `spawns` pattern in a rule, the `agent` of a delivery mode, or evidence_from in a gate"
        }
        NodeKind::Gate => {
            "a plan step, by gate:<id> or gates.met in a rule or close_requires, by a delivery mode, by needs, or by handoff.toml"
        }
        _ => {
            "a plan step's deliver:<id>, delivery.ready or delivery.ready:<id> in a rule, or a route of the delivery guard"
        }
    }
}

fn article(word: &str) -> &'static str {
    match word.starts_with(['a', 'e', 'i', 'o', 'u']) {
        true => "an",
        false => "a",
    }
}

/// Every definition among `all` that nothing names.
pub fn check(all: &[File], g: &Graph) -> Found {
    let mut roots = g.starts();
    roots.extend(
        (g.nodes.iter().enumerate())
            .filter(|(_, n)| n.person)
            .map(|(i, _)| i),
    );
    let reached = g.reached_from(&roots);
    let mut out = Found {
        report: Report::default(),
        note: None,
    };
    let mut unjudged = false;
    for (i, n) in g.nodes.iter().enumerate() {
        if !KINDS.contains(&n.kind) || !n.read || n.file == "built-in" {
            continue;
        }
        match search(g.whole(), reached[i].is_some()) {
            Fact::Unmet => {}
            Fact::Unknown => unjudged = true,
            Fact::Met => continue,
        }
        let file = all.iter().find(|f| f.shown == n.file);
        if let Some(f) = file.filter(|_| g.whole()) {
            out.report.extend(warning(f, n.kind, &n.id));
        }
    }
    if unjudged {
        let why = format!(
            "def.unreferenced not judged: {} file{} did not parse",
            g.unread.len(),
            if g.unread.len() == 1 { "" } else { "s" }
        );
        out.note = Some(why);
    }
    out
}

fn warning(f: &File, kind: NodeKind, id: &str) -> Report {
    let mut sink = Sink::new(&f.shown, &f.text);
    let span = words(&f.text, "id").first().map(|(_, s)| *s);
    let what = noun(kind);
    let why = format!("{what} {id} is named by nothing");
    let d = sink.push(Severity::Warning, "def.unreferenced", span, why);
    let named = format!("{} {what} is named by {}", article(what), namers(kind));
    d.notes.push(named);
    d.help = Some(
        "name it where it is owed, delete the file, or add called_by = \"person\" if only a person runs it"
            .to_owned(),
    );
    sink.report()
}
