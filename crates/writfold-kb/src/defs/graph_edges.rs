//! Reading the files `kb lint` read into [`super::graph::Graph`]'s nodes
//! and raw edges: every reference [`super::lint_refs`] and
//! [`crate::agents::refs`] resolve forwards, written once.
use super::graph::{Graph, HANDOFF, Handoff, Node, NodeKind, Place, Via, place};
use super::lint::{File, Kind};
use super::lint_refs::clean;
use super::{Sink, Slot, Value, toml};
use crate::agents::{Def, DefKind};
use crate::guard::event::Kind as Event;
use crate::guard::rules::Require;
use writfold_core::diag::Span;

/// What a reference names.
pub(super) enum Want {
    One(NodeKind, String),
    /// `gates.met`: each gate whose subject is a repository.
    AllGates,
    /// `delivery.ready` with no mode: each mode.
    AllModes,
    /// A pattern over the ids of a kind (`spawns`, `saw:skill:`).
    Glob(NodeKind, String),
}

/// A reference before it is resolved.
pub(super) struct Raw {
    pub from: usize,
    pub want: Want,
    pub key: &'static str,
    pub via: Via,
    pub at: Place,
    pub span: Option<Span>,
}

/// The words under `key` (a list, or one string) with where each is written.
pub(super) fn words(text: &str, key: &str) -> Vec<(String, Span)> {
    let doc = toml::read(text, &mut Sink::new("", text));
    match doc.get(key).map(|e| &e.value) {
        Some(Slot::Value(v)) => match &v.value {
            Value::List(items) => items.iter().map(|i| (i.str().to_owned(), i.span)).collect(),
            Value::Str(t) => vec![(t.text.clone(), v.span)],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn span_of(found: &[(String, Span)], word: &str) -> Option<Span> {
    found.iter().find(|(w, _)| w == word).map(|(_, s)| *s)
}

fn node(kind: NodeKind, id: &str, file: &str, candidate: bool) -> Node {
    Node {
        kind,
        id: id.to_owned(),
        file: file.to_owned(),
        candidate,
        read: true,
        person: false,
    }
}

/// The nodes of the files read, and the files that gave none.
pub(super) fn nodes(g: &mut Graph, all: &[File], handoff: &Handoff, defs: &[Def]) {
    for f in all {
        if let Some(kind) = crate::agents::refs::def_kind(f.kind) {
            let found = defs.iter().find(|d| d.kind == kind && d.shown == f.shown);
            match found {
                Some(d) => g.nodes.push(node(def_node(kind), &d.id, &f.shown, false)),
                None => g.miss(def_node(kind), &f.shown, &f.stem),
            }
            continue;
        }
        file_node(g, f);
    }
    for f in all.iter().filter(|f| super::called_by::is_person(&f.text)) {
        for n in g.nodes.iter_mut().filter(|n| n.file == f.shown && n.read) {
            n.person = !matches!(
                n.kind,
                NodeKind::Rule | NodeKind::Template | NodeKind::Route
            );
        }
    }
    for mode in crate::deliver::mode::MODES {
        if g.find(NodeKind::Mode, mode).is_none() {
            g.nodes.push(node(NodeKind::Mode, mode, "built-in", false));
        }
    }
    match handoff {
        Handoff::Absent => {}
        Handoff::Unreadable => g.miss(NodeKind::Handoff, HANDOFF, ""),
        Handoff::Text(_) => g
            .nodes
            .push(node(NodeKind::Handoff, "handoff", HANDOFF, false)),
    }
}

fn def_node(kind: DefKind) -> NodeKind {
    match kind {
        DefKind::Tool => NodeKind::Tool,
        DefKind::Skill => NodeKind::Skill,
        DefKind::Agent => NodeKind::Agent,
    }
}

fn file_node(g: &mut Graph, f: &File) {
    let relevant = matches!(
        f.kind,
        Kind::Gate
            | Kind::Guard
            | Kind::Template
            | Kind::Required
            | Kind::Mode
            | Kind::Delivery
            | Kind::RunPolicy
            | Kind::Flow
    );
    if !relevant {
        return;
    }
    if !clean(f) {
        g.miss(file_kind(f.kind), &f.shown, &f.stem);
        return;
    }
    if f.kind == Kind::Flow {
        // One rule node per row (#721): `<flow>.<row>`, at the flow file.
        let flow = crate::guard::flow::read(&f.text, &f.stem, &f.shown);
        for row in flow.iter().flat_map(|fl| &fl.rows) {
            g.nodes
                .push(node(NodeKind::Rule, &row.rule.id, &f.shown, false));
        }
        return;
    }
    let (kind, candidate) = match f.kind {
        Kind::Gate => match gate_of(f) {
            Some(d) => (NodeKind::Gate, d.on_candidate()),
            None => return g.miss(NodeKind::Gate, &f.shown, &f.stem),
        },
        Kind::Guard => (NodeKind::Rule, false),
        Kind::Template => (NodeKind::Template, false),
        Kind::Required => (NodeKind::Required, false),
        Kind::Mode => (NodeKind::Mode, false),
        Kind::RunPolicy => (NodeKind::RunPolicy, false),
        _ => return routes_nodes(g, f),
    };
    g.nodes.push(node(kind, &f.stem, &f.shown, candidate));
}

fn file_kind(kind: Kind) -> NodeKind {
    match kind {
        Kind::Gate => NodeKind::Gate,
        Kind::Guard | Kind::Flow => NodeKind::Rule,
        Kind::Template => NodeKind::Template,
        Kind::Required => NodeKind::Required,
        Kind::Mode => NodeKind::Mode,
        Kind::Delivery => NodeKind::Route,
        _ => NodeKind::RunPolicy,
    }
}

fn gate_of(f: &File) -> Option<crate::gate::def::Definition> {
    crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()
}

fn routes_of(f: &File) -> Vec<crate::deliver::route::Route> {
    let root = f
        .dir
        .parent()
        .and_then(std::path::Path::parent)
        .unwrap_or(&f.dir);
    crate::deliver::config_check::guard(&f.shown, &f.text, Some(root))
        .map(|g| g.routes)
        .unwrap_or_default()
}

fn routes_nodes(g: &mut Graph, f: &File) {
    if f.kind != Kind::Delivery {
        return;
    }
    for route in routes_of(f) {
        g.nodes
            .push(node(NodeKind::Route, &route.name(), &f.shown, false));
    }
}

/// Every reference in the files read.
pub(super) fn raws(g: &Graph, all: &[File], handoff: &Handoff, defs: &[Def]) -> Vec<Raw> {
    let mut out = Out::default();
    for d in defs {
        let Some(f) = all.iter().find(|f| f.shown == d.shown) else {
            continue;
        };
        let from = at_file(g, def_node(d.kind), &d.shown);
        let mut each = |key: &'static str, ids: &[String], kind| {
            let found = words(&f.text, key);
            for id in ids {
                let span = span_of(&found, id);
                out.put(
                    from,
                    Want::One(kind, id.clone()),
                    key,
                    (&f.text, &f.shown),
                    span,
                );
            }
        };
        each("skills", &d.skills, NodeKind::Skill);
        each("tools", &d.tools, NodeKind::Tool);
        each("needs", &d.needs, NodeKind::Gate);
        each("plan", d.plan.as_slice(), NodeKind::Template);
    }
    for f in all.iter().filter(|f| clean(f)) {
        file_raws(g, f, &mut out);
    }
    text_raws(g, all, &mut out);
    if let Handoff::Text(text) = handoff {
        let from = at_file(g, NodeKind::Handoff, HANDOFF);
        for (id, span) in words(text, "required") {
            out.put(
                from,
                Want::One(NodeKind::Gate, id),
                "required",
                (text, HANDOFF),
                Some(span),
            );
        }
    }
    out.0
}

/// The references in instruction text, as edges of kind `text`.
fn text_raws(g: &Graph, all: &[File], out: &mut Out) {
    for s in super::text_refs::sources(all) {
        let from = at_file(g, s.kind, &s.owner);
        for found in &s.refs {
            let Some(kind) = super::text_refs::node_kind(found.form) else {
                continue;
            };
            let span = Some(s.inline.unwrap_or(Span::new(found.start, found.end)));
            let want = Want::One(kind, found.target.clone());
            let at = place(&s.shown, &s.text, span);
            if let Some(from) = from {
                let key = found.form.word();
                out.0.push(Raw {
                    from,
                    want,
                    key,
                    via: Via::Text,
                    at,
                    span,
                });
            }
        }
    }
}

/// The references found so far.
#[derive(Default)]
pub(super) struct Out(Vec<Raw>);

impl Out {
    fn put(
        &mut self,
        from: Option<usize>,
        want: Want,
        key: &'static str,
        (text, file): (&str, &str),
        span: Option<Span>,
    ) {
        if let Some(from) = from {
            let at = place(file, text, span);
            self.0.push(Raw {
                from,
                want,
                key,
                via: Via::Key,
                at,
                span,
            });
        }
    }
}

fn at_file(g: &Graph, kind: NodeKind, file: &str) -> Option<usize> {
    (g.nodes.iter()).position(|n| n.kind == kind && n.file == file)
}

fn file_raws(g: &Graph, f: &File, out: &mut Out) {
    match f.kind {
        Kind::Gate => gate_raws(g, f, out),
        Kind::Guard => rule_raws(g, f, out),
        Kind::Flow => flow_raws(g, f, out),
        Kind::Template => template_raws(g, f, out),
        Kind::Required => required_raws(g, f, out),
        Kind::Mode => {
            let from = at_file(g, NodeKind::Mode, &f.shown);
            for (key, kind) in [("gates", NodeKind::Gate), ("agent", NodeKind::Agent)] {
                for (id, span) in words(&f.text, key) {
                    out.put(
                        from,
                        Want::One(kind, id),
                        key,
                        (&f.text, &f.shown),
                        Some(span),
                    );
                }
            }
        }
        Kind::Delivery => route_raws(g, f, out),
        Kind::RunPolicy => {
            let from = at_file(g, NodeKind::RunPolicy, &f.shown);
            for (word, span) in words(&f.text, "close_requires") {
                let want = Require::parse(&word).and_then(|r| require_want(&r));
                if let Some(want) = want {
                    out.put(
                        from,
                        want,
                        "close_requires",
                        (&f.text, &f.shown),
                        Some(span),
                    );
                }
            }
        }
        _ => {}
    }
}

fn gate_raws(g: &Graph, f: &File, out: &mut Out) {
    let from = at_file(g, NodeKind::Gate, &f.shown);
    let Some(spec) = gate_of(f).and_then(|d| d.checklist) else {
        return;
    };
    if let Some(from_gate) = &spec.generated {
        let span = words(&f.text, "items_from").first().map(|(_, s)| *s);
        let want = Want::One(NodeKind::Gate, from_gate.gate.clone());
        out.put(from, want, "items_from", (&f.text, &f.shown), span);
    }
    let found = words(&f.text, "evidence_from");
    for agent in spec.items.iter().flat_map(|i| &i.agents) {
        let span = found.first().map(|(_, s)| *s);
        let want = Want::One(NodeKind::Agent, agent.clone());
        out.put(from, want, "evidence_from", (&f.text, &f.shown), span);
    }
}

/// The reference a requirement is, when it is one.
fn require_want(r: &Require) -> Option<Want> {
    match r {
        Require::Gate(id) => Some(Want::One(NodeKind::Gate, id.clone())),
        Require::GatesMet => Some(Want::AllGates),
        Require::Saw(Event::Skill, pattern, _) => {
            Some(Want::Glob(NodeKind::Skill, pattern.clone()))
        }
        Require::Prepared(id) => Some(Want::One(NodeKind::Agent, id.clone())),
        Require::DeliveryReady(Some(m)) => Some(Want::One(NodeKind::Mode, m.clone())),
        Require::DeliveryReady(None) => Some(Want::AllModes),
        _ => None,
    }
}

fn rule_raws(g: &Graph, f: &File, out: &mut Out) {
    let from = at_file(g, NodeKind::Rule, &f.shown);
    let Ok(rule) = crate::guard::rules::parse(&f.text, &f.stem, &f.shown) else {
        return;
    };
    let found = words(&f.text, "require");
    for req in &rule.require {
        if let Some(want) = require_want(req) {
            let span = span_of(&found, &req.name());
            out.put(from, want, "require", (&f.text, &f.shown), span);
        }
    }
    let found = words(&f.text, "spawns");
    for pattern in rule.spawns.iter().filter(|p| !p.starts_with('!')) {
        let span = span_of(&found, pattern);
        let want = Want::Glob(NodeKind::Agent, pattern.clone());
        out.put(from, want, "spawns", (&f.text, &f.shown), span);
    }
}

/// The names a flow's rows make: each row's requirements and spawns, from
/// the row's own node.
fn flow_raws(g: &Graph, f: &File, out: &mut Out) {
    let Ok(flow) = crate::guard::flow::read(&f.text, &f.stem, &f.shown) else {
        return;
    };
    let found = words(&f.text, "require");
    let spawned = words(&f.text, "spawns");
    for row in &flow.rows {
        let from = g
            .nodes
            .iter()
            .position(|n| n.kind == NodeKind::Rule && n.file == f.shown && n.id == row.rule.id);
        for req in &row.rule.require {
            if let Some(want) = require_want(req) {
                let span = span_of(&found, &req.name());
                out.put(from, want, "require", (&f.text, &f.shown), span);
            }
        }
        for pattern in row.rule.spawns.iter().filter(|p| !p.starts_with('!')) {
            let span = span_of(&spawned, pattern);
            let want = Want::Glob(NodeKind::Agent, pattern.clone());
            out.put(from, want, "spawns", (&f.text, &f.shown), span);
        }
    }
}

fn template_raws(g: &Graph, f: &File, out: &mut Out) {
    let from = at_file(g, NodeKind::Template, &f.shown);
    let Ok((_, _, steps)) = crate::plan::template::check(&f.text, Some(&f.stem), &f.shown) else {
        return;
    };
    for step in &steps {
        for word in &step.gates {
            let span = crate::plan::refs::span_of(&f.text, &step.id, word);
            let want = match crate::deliver::step::mode_of(word) {
                Some(mode) => Want::One(NodeKind::Mode, mode.to_owned()),
                None => Want::One(NodeKind::Gate, word.clone()),
            };
            out.put(from, want, "gates", (&f.text, &f.shown), span);
        }
        if let Some(name) = &step.include {
            let span = crate::plan::refs::span_of(&f.text, &step.id, &format!("use={name}"));
            let want = Want::One(NodeKind::Template, name.clone());
            out.put(from, want, "use", (&f.text, &f.shown), span);
        }
    }
}

fn required_raws(g: &Graph, f: &File, out: &mut Out) {
    let from = at_file(g, NodeKind::Required, &f.shown);
    let Ok((_, items)) = crate::plan::required::parse_shown(f.text.as_bytes(), &f.shown) else {
        return;
    };
    for item in items {
        let want = Want::One(NodeKind::Template, item.str().to_owned());
        out.put(
            from,
            want,
            "templates",
            (&f.text, &f.shown),
            Some(item.span),
        );
    }
}

fn route_raws(g: &Graph, f: &File, out: &mut Out) {
    for route in routes_of(f) {
        let from = (g.nodes.iter())
            .position(|n| n.kind == NodeKind::Route && n.id == route.name() && n.file == f.shown);
        let Some(mode) = route.mode else {
            continue;
        };
        let span = f
            .text
            .find(&format!("mode={mode}"))
            .map(|at| Span::new(at, at + 5 + mode.len()));
        out.put(
            from,
            Want::One(NodeKind::Mode, mode),
            "routes",
            (&f.text, &f.shown),
            span,
        );
    }
}
