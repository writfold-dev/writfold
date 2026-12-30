//! Static type and declaration checker for `.vocab` rules (#1759, #1815).
//!
//! Runs before any record is read: catches variable shadowing (`name.shadow`),
//! bare values (`value.bare`), unknown relations/fields (`name.unknown` with
//! did-you-mean), field access on a many-valued set (`rule.many`), and
//! undeclared enum/state values (`value.undeclared` listing allowed values).
use super::rule_check_lookup::{
    declared_fields, declared_kinds, declared_relations, push_unknown_step, relation_target_kinds,
    resolve_field,
};
use super::{RuleDecl, Vocabulary};
use crate::defs::Sink;
use std::collections::BTreeMap;
use writfold_records::vocab::ast::*;
use writfold_sources::diag::{Report, Span};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum ExprKind {
    Record {
        kinds: Vec<String>,
        many: bool,
    },
    Value {
        owner_kind: String,
        field: String,
        allowed: Option<Vec<String>>,
        is_state: bool,
    },
    TextLit(String),
    IntLit,
    BoolLit,
}

/// Check every rule in `v` against `v`'s declarations.
pub fn check_all(v: &Vocabulary) -> Report {
    let mut report = Report::default();
    for file in &v.rules.files {
        if let Ok(rule) = &file.value {
            let mut sink = Sink::new(&file.shown, &file.text);
            check_rule(v, &file.ns, rule, &mut sink);
            let r = sink.report();
            if !r.diagnostics.is_empty() {
                report.extend(r);
            }
        }
    }
    report
}

/// Check one rule against `v`'s declarations.
pub fn check_rule(v: &Vocabulary, ns: &str, rule: &RuleDecl, sink: &mut Sink<'_>) {
    let mut env: BTreeMap<String, Vec<String>> = BTreeMap::new();
    check_formula(v, ns, &rule.formula, &mut env, sink);
}

fn check_formula(
    v: &Vocabulary,
    ns: &str,
    f: &Formula,
    env: &mut BTreeMap<String, Vec<String>>,
    sink: &mut Sink<'_>,
) {
    match f {
        Formula::Paren { inner, .. } | Formula::Not { inner, .. } => {
            check_formula(v, ns, inner, env, sink);
        }
        Formula::Bin { left, right, .. } => {
            check_formula(v, ns, left, env, sink);
            check_formula(v, ns, right, env, sink);
        }
        Formula::Quant { vars, body, .. } => {
            check_quant(v, ns, vars, body, env, sink);
        }
        Formula::SetTest { set, .. } => {
            let _ = check_set(v, ns, set, env, sink);
        }
        Formula::In { left, right, .. } => {
            let _ = check_operand(v, ns, left, env, sink);
            let _ = check_set(v, ns, right, env, sink);
        }
        Formula::Cmp {
            left, right, span, ..
        } => {
            let lt = check_operand(v, ns, left, env, sink);
            let rt = check_operand(v, ns, right, env, sink);
            check_value_against_literal(*span, lt.as_ref(), rt.as_ref(), sink);
            check_value_against_literal(*span, rt.as_ref(), lt.as_ref(), sink);
        }
    }
}

fn check_quant(
    v: &Vocabulary,
    ns: &str,
    vars: &[VarDecl],
    body: &Formula,
    env: &mut BTreeMap<String, Vec<String>>,
    sink: &mut Sink<'_>,
) {
    let mut added = Vec::new();
    let kinds = declared_kinds(v);
    let rels = declared_relations(v);
    let fields = declared_fields(v);
    for vd in vars {
        let set_ty = check_set(v, ns, &vd.set, env, sink);
        let bound_kinds = match set_ty {
            Some(ExprKind::Record { kinds, .. }) => kinds,
            _ => Vec::new(),
        };
        for n in &vd.names {
            if kinds.contains(&n.value) || rels.contains(&n.value) || fields.contains(&n.value) {
                sink.error(
                    "name.shadow",
                    Some(n.span),
                    format!(
                        "variable `{}` cannot share the name of a declared kind, relation, or field",
                        n.value
                    ),
                )
                .label("shadows a declaration");
            }
            let prev = env.insert(n.value.clone(), bound_kinds.clone());
            added.push((n.value.clone(), prev));
        }
    }
    check_formula(v, ns, body, env, sink);
    for (name, prev) in added.into_iter().rev() {
        if let Some(old) = prev {
            env.insert(name, old);
        } else {
            env.remove(&name);
        }
    }
}

fn check_value_against_literal(
    span: Span,
    side: Option<&ExprKind>,
    other: Option<&ExprKind>,
    sink: &mut Sink<'_>,
) {
    let (
        Some(ExprKind::Value {
            owner_kind,
            field,
            allowed: Some(allowed),
            is_state,
        }),
        Some(ExprKind::TextLit(lit)),
    ) = (side, other)
    else {
        return;
    };
    if allowed.iter().any(|a| a == lit) {
        return;
    }
    let what = if *is_state {
        format!("no state of `{owner_kind}` is {lit:?}")
    } else {
        format!("field `{field}` of `{owner_kind}` does not allow {lit:?}")
    };
    let listed = allowed
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    sink.error("value.undeclared", Some(span), what)
        .label("undeclared value")
        .help(format!("allowed values are {listed}"));
}

fn check_operand(
    v: &Vocabulary,
    ns: &str,
    op: &Operand,
    env: &BTreeMap<String, Vec<String>>,
    sink: &mut Sink<'_>,
) -> Option<ExprKind> {
    match op {
        Operand::Int(_, _) => Some(ExprKind::IntLit),
        Operand::Bool(_, _) => Some(ExprKind::BoolLit),
        Operand::Set(s) => check_set(v, ns, s, env, sink),
    }
}

fn check_set(
    v: &Vocabulary,
    ns: &str,
    set: &SetExpr,
    env: &BTreeMap<String, Vec<String>>,
    sink: &mut Sink<'_>,
) -> Option<ExprKind> {
    let mut many = set.terms.len() > 1;
    let mut out: Option<ExprKind> = None;
    for inter in &set.terms {
        if inter.joins.len() > 1 {
            many = true;
        }
        let mut inter_kinds: Option<Vec<String>> = None;
        for join in &inter.joins {
            let cur = check_join(v, ns, join, env, sink);
            if let Some(ExprKind::Record { kinds, many: jm }) = &cur {
                many = many || *jm;
                inter_kinds = match inter_kinds {
                    None => Some(kinds.clone()),
                    Some(prev) if prev.is_empty() => Some(kinds.clone()),
                    Some(prev) if kinds.is_empty() => Some(prev),
                    Some(_) => Some(kinds.clone()),
                };
            }
            if out.is_none() {
                out = cur;
            }
        }
        if let Some(kinds) = inter_kinds {
            out = Some(ExprKind::Record { kinds, many });
        }
    }
    out
}

fn check_join(
    v: &Vocabulary,
    ns: &str,
    join: &JoinExpr,
    env: &BTreeMap<String, Vec<String>>,
    sink: &mut Sink<'_>,
) -> Option<ExprKind> {
    let mut cur = match &join.head {
        JoinHead::Text(t, _) => {
            if join.steps.is_empty() {
                return Some(ExprKind::TextLit(t.clone()));
            }
            ExprKind::Record {
                kinds: Vec::new(),
                many: false,
            }
        }
        JoinHead::Name(n) => {
            if let Some(kinds) = env.get(&n.value) {
                ExprKind::Record {
                    kinds: kinds.clone(),
                    many: false,
                }
            } else if declared_kinds(v).contains(&n.value) {
                ExprKind::Record {
                    kinds: vec![n.value.clone()],
                    many: true,
                }
            } else {
                sink.error(
                    "value.bare",
                    Some(n.span),
                    format!("`{}` is no variable, kind or relation", n.value),
                )
                .label("bare word")
                .help(format!("a value is written in quotes: \"{}\"", n.value));
                return None;
            }
        }
    };
    for step in &join.steps {
        cur = check_step(v, ns, cur, step, sink)?;
    }
    Some(cur)
}

fn check_step(
    v: &Vocabulary,
    ns: &str,
    cur: ExprKind,
    step: &Step,
    sink: &mut Sink<'_>,
) -> Option<ExprKind> {
    let ExprKind::Record { kinds, many } = cur else {
        sink.error(
            "name.unknown",
            Some(step.span),
            format!("cannot read `.{}` on a scalar value", step.name.value),
        )
        .label("not a record");
        return None;
    };
    if let Some(nt) = &step.not_through
        && !declared_kinds(v).contains(&nt.value)
    {
        sink.error(
            "name.unknown",
            Some(nt.span),
            format!("`{}` is not a declared kind", nt.value),
        )
        .label("unknown kind");
    }
    let rels = declared_relations(v);
    if step.closure || step.inverse || rels.contains(&step.name.value) {
        if !rels.contains(&step.name.value) {
            push_unknown_step(v, &kinds, step, sink);
            return None;
        }
        let target_kinds = relation_target_kinds(v, ns, &step.name.value, step.inverse);
        return Some(ExprKind::Record {
            kinds: target_kinds,
            many: true,
        });
    }
    if many {
        sink.error(
            "rule.many",
            Some(step.span),
            format!(
                "`.{}` is asked of many records, and a field belongs to one record",
                step.name.value
            ),
        )
        .label("field on a set")
        .help(format!(
            "bind one record first: some d: <set> | d.{} = ...",
            step.name.value
        ));
        return None;
    }
    resolve_field(v, &kinds, step, sink)
}
