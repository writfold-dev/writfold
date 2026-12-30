//! A rule's `kinds` key (#476, RFC 2026-12-18-harness-direction 3b): one
//! rule file serves every host, scoped by the kind of effect instead of
//! a host's tool names. The decision is the proved
//! [`writfold_core::rulescope::kind::in_kind_scope`]
//! (`kind_scope_keeps_doubt`): a kind the host did not report keeps the
//! rule. This module reads the key, tells the call's kind, and warns about
//! a rule whose host tool names say what `kinds` would.
use super::event::{KIND, Kind as Event, VIA};
use super::require::REPORTS;
use crate::defs::Check;
use serde_json::{Map, Value};
use writfold_core::rulescope::kind::{Kind, in_kind_scope};
use writfold_sources::diag::{Report, Severity};

/// The words a rule file uses, with the kind each stands for.
pub const WORDS: [(&str, Kind); 6] = [
    ("read", Kind::Read),
    ("write", Kind::Write),
    ("shell", Kind::Shell),
    ("skill", Kind::Skill),
    ("spawn", Kind::Spawn),
    ("tool", Kind::Tool),
];

/// The key's kinds: `Some(empty)` when absent, `None` when a word is
/// wrong (reported).
pub fn read(c: &mut Check<'_>) -> Option<Vec<Kind>> {
    let items = super::rule_lists::strings(c, "kinds")?;
    let names: Vec<&str> = WORDS.iter().map(|(w, _)| *w).collect();
    let mut out: Vec<Kind> = Vec::new();
    let mut ok = true;
    for item in items {
        match WORDS.iter().find(|(w, _)| *w == item.str()) {
            Some((_, k)) if !out.contains(k) => out.push(*k),
            Some(_) => {
                let why = format!("`kinds` names {} twice", item.str());
                c.error("value.twice", Some(item.span), why)
                    .label("named again");
                ok = false;
            }
            None => {
                let why = format!("unknown kind {:?}", item.str());
                c.unknown_value(item.span, why, "not a kind", item.str(), &names, '"');
                ok = false;
            }
        }
    }
    ok.then_some(out)
}

/// The rule-file kind of an event kind.
pub fn of_event(kind: Event) -> Kind {
    match kind {
        Event::Shell => Kind::Shell,
        Event::FileWrite => Kind::Write,
        Event::FileRead => Kind::Read,
        Event::Skill => Kind::Skill,
        Event::Spawn => Kind::Spawn,
        Event::Tool => Kind::Tool,
    }
}

/// The kind a canonical call reports: the harness's own ([`KIND`]), else
/// Claude Code's by its tool name. `None` when the host's own list of the
/// kinds it reports ([`REPORTS`]) leaves this one out: it did not say.
pub fn reported(input: &Map<String, Value>) -> Option<Kind> {
    let kind = match input.get(KIND).and_then(Value::as_str) {
        Some(name) => Event::parse(name)?,
        None if input.get(VIA).is_some() => Event::Tool,
        None => {
            super::binding::Binding::claude_code()
                .read(input, "hook")
                .kind
        }
    };
    let told = input
        .get(REPORTS)
        .and_then(Value::as_array)
        .is_none_or(|kinds| kinds.iter().any(|k| k.as_str() == Some(kind.name())));
    told.then(|| of_event(kind))
}

/// Whether a rule with `listed` kinds judges the call (no key: it does).
pub fn judges(listed: &[Kind], input: &Map<String, Value>) -> bool {
    in_kind_scope(!listed.is_empty(), listed, reported(input))
}

/// The kind every named tool of Claude Code's binding stands for, when
/// they all stand for one (other than the catch-all `tool`).
fn single(tools: &[String]) -> Option<Kind> {
    let binding = super::binding::Binding::claude_code();
    let mut found: Option<Kind> = None;
    for tool in tools {
        let mut event = Map::new();
        event.insert("tool_name".into(), Value::from(tool.as_str()));
        let kind = of_event(binding.read(&event, "lint").kind);
        if kind == Kind::Tool || found.is_some_and(|f| f != kind) {
            return None;
        }
        found = Some(kind);
    }
    found
}

/// The warning for a rule that names host tools where `kinds` would say
/// the same; `None` when it says something `kinds` cannot.
pub fn hint(text: &str, shown: &str, rule: &super::rules::Rule) -> Option<Report> {
    if !rule.kinds.is_empty() || !rule.commands.is_empty() || !rule.spawns.is_empty() {
        return None;
    }
    let kind = single(&rule.tools)?;
    let word = WORDS.iter().find(|(_, k)| *k == kind)?.0;
    let mut c = Check::read(shown, text, "a guard rule");
    let span = c.list("tools").got()?.span;
    let why = format!(
        "tools {:?} are Claude Code's names; kinds = [\"{word}\"] says the same under every host",
        rule.tools
    );
    c.sink
        .push(Severity::Warning, "rule.kinds-would-say", Some(span), why);
    Some(c.sink.report())
}
