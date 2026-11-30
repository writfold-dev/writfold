//! `kb lint`: a checklist's `evidence_from` word `agent:<profile>` (#233)
//! names an agent profile that is defined (`.writfold/agents/<id>.toml`);
//! one that is not is `ref.undefined`. File reading and matching, tested.
use super::lint::{File, Kind};
use super::{Sink, Slot, toml};
use writfold_core::diag::{Report, Severity};

/// The fault for one gate file, if a profile it names is not defined.
fn file(f: &File, agents: &[&str]) -> Option<Report> {
    let d = crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()?;
    let spec = d.checklist.as_ref()?;
    let missing: Vec<&str> = (spec.items.iter())
        .flat_map(|i| &i.agents)
        .map(String::as_str)
        .filter(|a| !agents.contains(a))
        .collect();
    if missing.is_empty() {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let span = doc.get("evidence_from").and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    for id in missing {
        let why = format!(
            "`evidence_from` names agent:{id}, but no agent profile {id} is defined (.writfold/agents/{id}.toml)"
        );
        let d = sink.push(Severity::Error, "ref.undefined", span, why);
        d.label = "not a defined agent".into();
    }
    Some(sink.report())
}

/// Every such fault among `all`.
pub fn check(all: &[File]) -> Report {
    let agents: Vec<&str> = (all.iter())
        .filter(|f| f.kind == Kind::Agent)
        .map(|f| f.stem.as_str())
        .collect();
    let mut report = Report::default();
    for f in all.iter().filter(|f| f.kind == Kind::Gate) {
        if let Some(found) = file(f, &agents) {
            report.extend(found);
        }
    }
    report
}
