//! Resolving a skill's or profile's references into the facts
//! [`writfold_core::compose`] decides on, and `kb lint`'s diagnostics for
//! them. A reference to a file that exists but has errors is not reported
//! again by the lint (its own faults are); `agent inspect` refuses on it.
use super::{Def, DefKind};
use crate::defs::files::{File, Kind, clean, span_of, words};
use crate::defs::graph::{Graph, Node, NodeKind, Raw, Via, Want, place};
use crate::defs::{Sink, Slot, Value, toml};
use writfold_core::compose::{RefFact, Refusal, closure, covers};
use writfold_sources::diag::{Report, Severity, Span};

/// The graph node kind of a tool, skill or agent profile.
pub fn node_kind(kind: DefKind) -> NodeKind {
    match kind {
        DefKind::Tool => NodeKind::Tool,
        DefKind::Skill => NodeKind::Skill,
        DefKind::Agent => NodeKind::Agent,
    }
}

/// Every tool, skill and profile in both roots, and what names what
/// among all the definitions read ([`Graph`]).
pub struct Table {
    pub defs: Vec<Def>,
    pub graph: Graph,
}

pub fn def_kind(kind: Kind) -> Option<DefKind> {
    match kind {
        Kind::Tool => Some(DefKind::Tool),
        Kind::Skill => Some(DefKind::Skill),
        Kind::Agent => Some(DefKind::Agent),
        _ => None,
    }
}

/// The tools, skills and profiles of every file `kb lint` read that
/// parsed.
pub fn read(all: &[File]) -> Vec<Def> {
    let mut defs = Vec::new();
    for f in all {
        let Some(kind) = def_kind(f.kind) else {
            continue;
        };
        let top = super::inspect::top_of(&f.dir);
        if let Ok(def) = super::manifest::check(kind, &f.text, &f.stem, &f.shown, &top)
            && f.report.errors() == 0
        {
            defs.push(def);
        }
    }
    defs
}

/// The run-level table of definitions `agent inspect` and `agents::refs` read
/// (tools, skills, profiles, gates, templates, modes) with their key and
/// instruction-text references.
pub fn table(all: &[File]) -> Table {
    let defs = read(all);
    let graph = run_graph(all, &defs);
    Table { defs, graph }
}

fn run_node(kind: NodeKind, id: &str, file: &str, candidate: bool) -> Node {
    Node {
        kind,
        id: id.to_owned(),
        file: file.to_owned(),
        candidate,
        read: true,
        person: false,
    }
}

fn run_nodes(g: &mut Graph, all: &[File], defs: &[Def]) {
    for f in all {
        if let Some(kind) = def_kind(f.kind) {
            let found = defs.iter().find(|d| d.kind == kind && d.shown == f.shown);
            match found {
                Some(d) => g
                    .nodes
                    .push(run_node(node_kind(kind), &d.id, &f.shown, false)),
                None => g.miss(node_kind(kind), &f.shown, &f.stem),
            }
            continue;
        }
        let kind = match f.kind {
            Kind::Gate => NodeKind::Gate,
            Kind::Template => NodeKind::Template,
            Kind::Mode => NodeKind::Mode,
            _ => continue,
        };
        if !clean(f) {
            g.miss(kind, &f.shown, &f.stem);
            continue;
        }
        let candidate = if f.kind == Kind::Gate {
            match crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok() {
                Some(d) => d.on_candidate(),
                None => {
                    g.miss(NodeKind::Gate, &f.shown, &f.stem);
                    continue;
                }
            }
        } else {
            false
        };
        g.nodes.push(run_node(kind, &f.stem, &f.shown, candidate));
    }
    for mode in crate::deliver::mode::MODES {
        if g.find(NodeKind::Mode, mode).is_none() {
            g.nodes
                .push(run_node(NodeKind::Mode, mode, "built-in", false));
        }
    }
}

fn run_graph(all: &[File], defs: &[Def]) -> Graph {
    let mut g = Graph::default();
    run_nodes(&mut g, all, defs);
    let at_file = |g: &Graph, kind: NodeKind, file: &str| {
        (g.nodes.iter()).position(|n| n.kind == kind && n.file == file)
    };
    let mut raws = Vec::new();
    for d in defs {
        let Some(f) = all.iter().find(|f| f.shown == d.shown) else {
            continue;
        };
        let Some(from) = at_file(&g, node_kind(d.kind), &d.shown) else {
            continue;
        };
        for (key, ids, kind) in [
            ("skills", d.skills.as_slice(), NodeKind::Skill),
            ("tools", d.tools.as_slice(), NodeKind::Tool),
            ("needs", d.needs.as_slice(), NodeKind::Gate),
            ("plan", d.plan.as_slice(), NodeKind::Template),
        ] {
            let found = words(&f.text, key);
            for id in ids {
                let span = span_of(&found, id);
                raws.push(Raw {
                    from,
                    want: Want::One(kind, id.clone()),
                    key,
                    via: Via::Key,
                    at: place(&f.shown, &f.text, span),
                    span,
                });
            }
        }
    }
    for s in super::text_refs::sources(all) {
        let Some(from) = at_file(&g, s.kind, &s.owner) else {
            continue;
        };
        for found in &s.refs {
            let Some(kind) = super::text_refs::node_kind(found.form) else {
                continue;
            };
            let span = Some(s.inline.unwrap_or(Span::new(found.start, found.end)));
            raws.push(Raw {
                from,
                want: Want::One(kind, found.target.clone()),
                key: found.form.word(),
                via: Via::Text,
                at: place(&s.shown, &s.text, span),
                span,
            });
        }
    }
    for raw in raws {
        g.resolve(raw);
    }
    g
}

impl Table {
    /// What a reference to `id` as a `kind` finds.
    pub fn fact(&self, kind: DefKind, id: &str) -> RefFact {
        self.graph.fact(node_kind(kind), id)
    }

    pub fn find(&self, kind: DefKind, id: &str) -> Option<&Def> {
        (self.defs.iter()).find(|d| d.kind == kind && d.id == id)
    }

    fn plan_fact(&self, plan: &str) -> RefFact {
        match self.graph.find(NodeKind::Template, plan) {
            Some(_) => RefFact::Found,
            None => RefFact::Missing,
        }
    }
}

/// One reference in the order the kernel reads them.
pub struct Ref {
    /// `skill`, `tool`, `plan`.
    pub what: &'static str,
    pub id: String,
    /// The definition naming it, and the key it is written under.
    pub from: String,
    pub key: &'static str,
    pub fact: RefFact,
}

/// A profile's references (its skills in order, its tools, each found
/// skill's tools and plan), the tools its skills need, and those it grants.
pub fn facts(t: &Table, p: &Def) -> (Vec<Ref>, Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let mut refs: Vec<Ref> = Vec::new();
    let mut push = |what, id: &str, from: &Def, key, fact| {
        let (id, from) = (id.to_owned(), from.shown.clone());
        refs.push(Ref {
            what,
            id,
            from,
            key,
            fact,
        });
    };
    for s in &p.skills {
        push("skill", s, p, "skills", t.fact(DefKind::Skill, s));
    }
    for tool in &p.tools {
        push("tool", tool, p, "tools", t.fact(DefKind::Tool, tool));
    }
    let mut required: Vec<Vec<u8>> = Vec::new();
    for skill in p.skills.iter().filter_map(|s| t.find(DefKind::Skill, s)) {
        for tool in &skill.tools {
            push("tool", tool, skill, "tools", t.fact(DefKind::Tool, tool));
            if !required.iter().any(|r| r == tool.as_bytes()) {
                required.push(tool.as_bytes().to_vec());
            }
        }
        if let Some(plan) = &skill.plan {
            push("plan", plan, skill, "plan", t.plan_fact(plan));
        }
    }
    let granted = p.tools.iter().map(|g| g.as_bytes().to_vec()).collect();
    (refs, required, granted)
}

/// The kernel's decision over a profile's facts.
pub fn decide(refs: &[Ref], required: &[Vec<u8>], granted: &[Vec<u8>]) -> Result<(), Refusal> {
    let facts: Vec<RefFact> = refs.iter().map(|r| r.fact).collect();
    closure(&facts, required, granted)
}

/// Why a reference fact is a fault, or `None` when it resolves.
pub fn fault(r: &Ref) -> Option<(&'static str, String)> {
    let what = r.what;
    match r.fact {
        RefFact::Found => None,
        RefFact::Missing => Some(("ref.undefined", format!("no {what} {:?} is defined", r.id))),
        RefFact::WrongKind => Some((
            "ref.wrong-kind",
            format!("{:?} is defined, but not as a {what}", r.id),
        )),
        RefFact::Twice => Some((
            "file.twice",
            format!(
                "{what} {:?} is defined in both the KB root and the repository",
                r.id
            ),
        )),
    }
}

fn key_span(text: &str, key: &str) -> Option<Span> {
    crate::defs::Check::read("", text, "a definition").key_span(key)
}

fn item_span(text: &str, key: &str, value: &str) -> Option<Span> {
    let doc = toml::read(text, &mut Sink::new("", text));
    let Some(Slot::Value(v)) = doc.get(key).map(|e| &e.value) else {
        return None;
    };
    match &v.value {
        Value::List(items) => items.iter().find(|i| i.str() == value).map(|i| i.span),
        Value::Str(_) => Some(v.span),
        Value::Int(_) | Value::Ints(_) | Value::Bool(_) => None,
    }
}

/// `kb lint`'s reference faults for the three kinds: each unresolved
/// reference in a skill or profile (not one already reported as a file in
/// both roots), and each tool a listed skill needs that the profile does
/// not grant.
pub fn lint(all: &[File]) -> Report {
    let t = table(all);
    let mut report = Report::default();
    let mut emit = |file: &File, span, (code, why): (&'static str, String), label: &str| {
        let mut sink = Sink::new(&file.shown, &file.text);
        let d = sink.push(Severity::Error, code, span, why);
        d.label = label.to_owned();
        report.extend(sink.report());
    };
    for def in &t.defs {
        let Some(file) = all.iter().find(|f| f.shown == def.shown) else {
            continue;
        };
        let (refs, required, granted) = match def.kind {
            DefKind::Agent => facts(&t, def),
            DefKind::Skill => (skill_refs(&t, def), Vec::new(), Vec::new()),
            DefKind::Tool => continue,
        };
        for r in refs
            .iter()
            .filter(|r| r.from == def.shown && r.fact != RefFact::Twice)
        {
            if let Some(fault) = fault(r) {
                emit(
                    file,
                    item_span(&file.text, r.key, &r.id),
                    fault,
                    "unresolved",
                );
            }
        }
        for gate in (def.needs.iter()).filter(|g| !gate_defined(all, g)) {
            let why = format!("no gate {gate:?}: define .writfold/gates/{gate}.toml");
            emit(
                file,
                item_span(&file.text, "needs", gate),
                ("ref.undefined", why),
                "no such gate",
            );
        }
        let mut need = required.clone();
        while let Some(i) = covers(&need, &granted) {
            let tool = String::from_utf8_lossy(&need[i]).into_owned();
            let why = format!("a listed skill needs tool {tool:?}, and `tools` does not grant it");
            emit(
                file,
                key_span(&file.text, "tools"),
                ("value.unmeetable", why),
                "not granted",
            );
            need.remove(i);
        }
    }
    report
}

/// Whether a gate definition file named `id` is among those read.
fn gate_defined(all: &[File], id: &str) -> bool {
    (all.iter()).any(|f| matches!(f.kind, Kind::Gate) && f.stem == id)
}

fn skill_refs(t: &Table, s: &Def) -> Vec<Ref> {
    let mut refs: Vec<Ref> = (s.tools.iter())
        .map(|tool| Ref {
            what: "tool",
            id: tool.clone(),
            from: s.shown.clone(),
            key: "tools",
            fact: t.fact(DefKind::Tool, tool),
        })
        .collect();
    if let Some(plan) = &s.plan {
        refs.push(Ref {
            what: "plan",
            id: plan.clone(),
            from: s.shown.clone(),
            key: "plan",
            fact: t.plan_fact(plan),
        });
    }
    refs
}
