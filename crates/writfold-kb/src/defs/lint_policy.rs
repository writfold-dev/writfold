//! The policy warnings `kb lint` gives (policy spec 2.3): a checklist that
//! restricts `not_applicable` while its gate still accepts a waiver, and a
//! delivery mode that lists `references.denied` or a mechanical gate while
//! taking a waiver of it. Each is then one waive from being moot. A
//! warning, not an error: a team may want exactly that.
use super::lint::{File, Kind};
use super::{Sink, Slot, toml};
use writfold_core::diag::{Report, Severity};

/// The warning for one file, if it applies.
fn waivable(f: &File) -> Option<Report> {
    let d = crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()?;
    let spec = d.checklist.as_ref()?;
    spec.lists.na.as_ref()?;
    if !d.policy().waived {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let span = doc.get("not_applicable").and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    let why = format!(
        "checklist {} restricts not_applicable but accepts a waiver: gate waive {} sets the whole checklist aside",
        d.id, d.id
    );
    let w = sink.push(Severity::Warning, "policy.waivable", span, why);
    w.label = "restricted here".into();
    w.help = Some(
        "add accept = [\"attested\"] to refuse waivers, or keep it if a waiver is wanted".into(),
    );
    Some(sink.report())
}

/// The warning for a checklist whose `takes` leaves out `look` while it
/// lists items in `none_found` (#232): a none-found row cites looks, and
/// `takes` does not narrow it, so the two keys say different things.
fn none_found_untaken(f: &File) -> Option<Report> {
    let d = crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()?;
    let spec = d.checklist.as_ref()?;
    let list = spec.provenance.takes.as_ref()?;
    let none = spec.lists.none.as_ref().is_some_and(|l| !l.is_empty());
    if !none || list.contains(&writfold_core::bind::Issuer::Look) {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let span = doc.get("takes").and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    let why = format!(
        "checklist {} takes {} but lists items in none_found, whose rows cite looks: takes does not narrow a none-found row",
        d.id,
        crate::gate::checklist::takes::phrase(list)
    );
    let w = sink.push(Severity::Warning, "value.conflict", span, why);
    w.label = "no look here".into();
    w.help = Some("add \"look\" to takes, or take the items out of none_found".into());
    Some(sink.report())
}

/// The warning for a delivery mode that lists `references.denied` or a
/// mechanical gate and still takes a waiver of it (no `waivable`, or one
/// that names it): the deny list is then one `deliver waive` from moot.
fn mode_waivable(f: &File) -> Option<Report> {
    if f.stem == "guard" || f.stem.starts_with("deny-") {
        return None;
    }
    let root = f.dir.parent().and_then(std::path::Path::parent)?;
    let mode = crate::deliver::mode::mode(root, &f.stem).ok()?;
    let deny = crate::deliver::config::Deny {
        audience: "internal".into(),
        path: None,
        rules: Vec::new(),
    };
    let ob = crate::deliver::config::obligations(&mode, &deny)
        .into_iter()
        .find(|o| {
            o.accept().waived
                && (o.name == crate::deliver::config::REFERENCES
                    || o.gate.as_ref().is_some_and(|g| g.class == "mechanical"))
        })?;
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let key = match ob.gate {
        Some(_) => "gates",
        None => "checks",
    };
    let span = doc.get(key).and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    let why = format!(
        "mode {} lists {} and takes a waiver of it: deliver waive sets it aside",
        mode.name, ob.name
    );
    let w = sink.push(Severity::Warning, "policy.waivable", span, why);
    w.label = "listed here".into();
    w.help = Some(match ob.gate {
        Some(g) => format!("add accept = [\"satisfied\"] to .writfold/gates/{}.toml to refuse waivers, or keep it if a waiver is wanted", g.id),
        None => "add waivable = [] (or the names a waiver may set aside) to refuse it, or keep it if a waiver is wanted".into(),
    });
    Some(sink.report())
}

/// The warning for a template whose loop step (`loop=`, #78) can be ended
/// by whoever walks it with a statement: every gate of the step is
/// `attested` or `checklist` class, or accepts a waiver.
fn self_exit(f: &File, all: &[File]) -> Option<Report> {
    let (_, _, steps) =
        crate::plan::template_check::check(&f.text, Some(&f.stem), &f.shown).ok()?;
    let gate = |id: &str| {
        let g = all.iter().find(|g| g.kind == Kind::Gate && g.stem == id)?;
        crate::gate::def_check::check(&g.text, &g.stem, g.origin, &g.dir, &g.shown).ok()
    };
    let step = steps.iter().find(|s| {
        s.repeat.is_some()
            && !s.gates.is_empty()
            && s.gates.iter().all(|id| {
                gate(id).is_some_and(|d| {
                    matches!(d.class.as_str(), "attested" | "checklist") || d.policy().waived
                })
            })
    })?;
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let span = doc.get("steps").and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    let why = format!(
        "loop step {} ends on gates its walker can meet with a statement ({}): the loop is one attest or waive from done",
        step.id,
        step.gates.join(", ")
    );
    let w = sink.push(Severity::Warning, "policy.self-exit", span, why);
    w.label = "loop here".into();
    w.help = Some("add a mechanical gate to the step, or accept = [\"satisfied\"] on its gates, or keep it if a statement is the exit you want".into());
    Some(sink.report())
}

/// Every policy warning of the definition files.
pub fn check(all: &[File]) -> Report {
    let mut report = Report::default();
    for f in all.iter() {
        let found = match f.kind {
            Kind::Gate => {
                if let Some(found) = none_found_untaken(f) {
                    report.extend(found);
                }
                waivable(f)
            }
            Kind::Mode => mode_waivable(f),
            Kind::Template => self_exit(f, all),
            _ => None,
        };
        if let Some(found) = found {
            report.extend(found);
        }
    }
    report
}
