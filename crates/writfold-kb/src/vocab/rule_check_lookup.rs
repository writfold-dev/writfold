//! Vocabulary lookup helpers for static rule type-checking (#1759, #1815).
use super::builtin::{BUILTIN_KINDS, BuiltinField};
use super::rule_check::ExprKind;
use super::{Allowed, FieldType, LINK_TYPES, Vocabulary};
use crate::defs::Sink;
use std::collections::BTreeSet;
use writfold_records::vocab::ast::Step;
use writfold_sources::diag::suggest::suggest;

pub(super) fn declared_kinds(v: &Vocabulary) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = BUILTIN_KINDS.iter().map(|b| b.name.to_owned()).collect();
    for f in &v.kinds.files {
        if f.value.is_ok() {
            out.insert(f.qname());
            out.insert(f.stem.clone());
        }
    }
    out
}

pub(super) fn declared_relations(v: &Vocabulary) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = LINK_TYPES.iter().map(|s| (*s).to_owned()).collect();
    for b in BUILTIN_KINDS {
        for r in b.relations {
            out.insert((*r).to_owned());
        }
    }
    for f in &v.relations.files {
        if f.value.is_ok() {
            out.insert(f.qname());
            out.insert(f.stem.clone());
        }
    }
    out
}

pub(super) fn declared_fields(v: &Vocabulary) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = ["state", "id", "title", "status"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    for b in BUILTIN_KINDS {
        for f in b.fields {
            out.insert(f.key.to_owned());
        }
    }
    for f in &v.kinds.files {
        if let Ok(k) = &f.value {
            for key in &k.required {
                out.insert(key.clone());
            }
            for fd in &k.fields {
                out.insert(fd.key.value.clone());
            }
        }
    }
    out
}

pub(super) fn relation_target_kinds(
    v: &Vocabulary,
    ns: &str,
    rel: &str,
    inverse: bool,
) -> Vec<String> {
    let Some(decl) = v
        .relations
        .get(rel)
        .or_else(|| match v.relations.find(ns, rel) {
            super::names::Found::One(i) => v.relations.files.get(i)?.value.as_ref().ok(),
            _ => None,
        })
    else {
        return Vec::new();
    };
    let end = if inverse { decl.left() } else { decl.right() };
    end.map(|w| w.words.clone()).unwrap_or_default()
}

pub(super) fn resolve_field(
    v: &Vocabulary,
    kinds: &[String],
    step: &Step,
    sink: &mut Sink<'_>,
) -> Option<ExprKind> {
    let owner = kinds.first().cloned().unwrap_or_else(|| "record".into());
    if step.name.value == "state" {
        return Some(ExprKind::Value {
            owner_kind: owner,
            field: "state".into(),
            allowed: allowed_states(v, kinds),
            is_state: true,
        });
    }
    if let Some(found) = lookup_field_on_kinds(v, kinds, &step.name.value) {
        return Some(found);
    }
    if kinds.is_empty() && declared_fields(v).contains(&step.name.value) {
        return Some(ExprKind::Value {
            owner_kind: owner,
            field: step.name.value.clone(),
            allowed: None,
            is_state: false,
        });
    }
    push_unknown_step(v, kinds, step, sink);
    None
}

fn allowed_states(v: &Vocabulary, kinds: &[String]) -> Option<Vec<String>> {
    let mut states = Vec::new();
    for kname in kinds {
        if let Some(b) = BUILTIN_KINDS.iter().find(|b| b.name == kname) {
            for s in b.states {
                if !states.contains(&(*s).to_owned()) {
                    states.push((*s).to_owned());
                }
            }
            continue;
        }
        if let super::names::Found::One(at) = v.kinds.find("", kname)
            && let super::chain::Taken::Named(lname, lns) = v.lifecycle_of(at)
            && let super::names::Found::One(li) = v.lifecycles.find(lns, lname)
            && let Some(Ok(life)) = v.lifecycles.files.get(li).map(|f| &f.value)
        {
            for s in &life.states {
                if !states.contains(s) {
                    states.push(s.clone());
                }
            }
        }
    }
    (!states.is_empty()).then_some(states)
}

fn lookup_field_on_kinds(v: &Vocabulary, kinds: &[String], key: &str) -> Option<ExprKind> {
    for kname in kinds {
        if let Some(b) = BUILTIN_KINDS.iter().find(|b| b.name == kname)
            && let Some(bf) = b.fields.iter().find(|f| f.key == key)
        {
            return Some(builtin_field_kind(kname, bf));
        }
        if let Some(found) = lookup_declared_field(v, kname, key) {
            return Some(found);
        }
    }
    None
}

fn lookup_declared_field(v: &Vocabulary, kname: &str, key: &str) -> Option<ExprKind> {
    let super::names::Found::One(at) = v.kinds.find("", kname) else {
        return None;
    };
    let (chain, _) = v.chain(at);
    for idx in chain {
        let Some(Ok(k)) = v.kinds.files.get(idx).map(|f| &f.value) else {
            continue;
        };
        if let Some(fd) = k.fields.iter().find(|f| f.key.value == key) {
            if fd.ty.value == FieldType::Ref {
                let targets = fd.to.as_ref().map(|w| w.words.clone()).unwrap_or_default();
                return Some(ExprKind::Record {
                    kinds: targets,
                    many: false,
                });
            }
            let allowed = fd.allowed.as_ref().map(|list| {
                list.iter()
                    .filter_map(|a| match &a.value {
                        Allowed::Text(t) => Some(t.clone()),
                        Allowed::Int(_) => None,
                    })
                    .collect::<Vec<_>>()
            });
            return Some(ExprKind::Value {
                owner_kind: kname.to_owned(),
                field: key.to_owned(),
                allowed: allowed.filter(|a| !a.is_empty()),
                is_state: false,
            });
        }
        if k.required.iter().any(|r| r == key) {
            return Some(ExprKind::Value {
                owner_kind: kname.to_owned(),
                field: key.to_owned(),
                allowed: None,
                is_state: false,
            });
        }
    }
    None
}

fn builtin_field_kind(owner: &str, bf: &BuiltinField) -> ExprKind {
    ExprKind::Value {
        owner_kind: owner.to_owned(),
        field: bf.key.to_owned(),
        allowed: None,
        is_state: false,
    }
}

pub(super) fn push_unknown_step(
    v: &Vocabulary,
    kinds: &[String],
    step: &Step,
    sink: &mut Sink<'_>,
) {
    let owner = kinds.first().map_or("record", String::as_str);
    let mut candidates: Vec<String> = declared_relations(v).into_iter().collect();
    candidates.extend(declared_fields(v));
    let refs: Vec<&str> = candidates.iter().map(String::as_str).collect();
    let d = sink.error(
        "name.unknown",
        Some(step.span),
        format!("`{}` is no relation or field of `{owner}`", step.name.value),
    );
    d.label("unknown relation or field");
    if let Some(near) = suggest(&step.name.value, &refs).first() {
        d.help(format!("did you mean: .{near}"));
    }
}
