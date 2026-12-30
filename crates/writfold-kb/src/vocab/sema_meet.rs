//! Multi-parent `field_meet` and `shape_narrows` checks (#1814), backed by the
//! proved kernels [`writfold_core::vocab::graph::field_meet`] and
//! [`writfold_core::vocab::graph::shape_narrows`].
use super::sema::{Ent, Input, whence};
use super::sema_graph::ancestors;
use super::{FieldDecl, FieldType, Kind};
use crate::defs::Sink;
use std::collections::BTreeSet;
use writfold_core::vocab::Shape;
use writfold_core::vocab::graph::{field_meet, shape_narrows};
use writfold_sources::diag::Severity;

pub(super) fn field_shape(f: &FieldDecl) -> Shape {
    match f.element() {
        FieldType::String if f.allowed.is_some() => Shape::OneOf,
        FieldType::String | FieldType::Ref | FieldType::List => Shape::Text,
        FieldType::Integer => Shape::Int(
            f.minimum.as_ref().map(|n| n.value),
            f.maximum.as_ref().map(|n| n.value),
        ),
        FieldType::Boolean => Shape::Bool,
    }
}

fn allowed_subset(sub: &FieldDecl, sup: &FieldDecl) -> bool {
    let Some(sup_words) = &sup.allowed else {
        return true;
    };
    let Some(sub_words) = &sub.allowed else {
        return false;
    };
    sub_words
        .iter()
        .all(|a| sup_words.iter().any(|b| a.value == b.value))
}

fn to_narrows(
    (sub_ent, sub): (&Ent<'_, Kind>, &FieldDecl),
    (sup_ent, sup): (&Ent<'_, Kind>, &FieldDecl),
    input: &Input<'_>,
) -> bool {
    let Some(sup_to) = &sup.to else { return true };
    let Some(sub_to) = &sub.to else { return false };
    let allowed: Vec<&str> = sup_to
        .words
        .iter()
        .filter_map(|w| input.kind(sup_ent.ns(), w))
        .map(|k| k.qname.as_str())
        .collect();
    sub_to.words.iter().all(|w| {
        let Some(k) = input.kind(sub_ent.ns(), w) else {
            return false;
        };
        std::iter::once(k.qname.as_str())
            .chain(ancestors(k, input).into_iter().map(|p| p.qname.as_str()))
            .any(|name| allowed.contains(&name))
    })
}

fn decl_narrows(
    sub: (&Ent<'_, Kind>, &FieldDecl),
    sup: (&Ent<'_, Kind>, &FieldDecl),
    input: &Input<'_>,
) -> bool {
    let (sf, tf) = (sub.1, sup.1);
    if sf.ty.value != tf.ty.value || sf.element() != tf.element() {
        return false;
    }
    if sf.format.as_ref().map(|x| x.value) != tf.format.as_ref().map(|x| x.value) {
        return false;
    }
    if sf.nullable.is_some() && tf.nullable.is_none() {
        return false;
    }
    let words_sub = allowed_subset(sf, tf);
    if !shape_narrows(&field_shape(sf), &field_shape(tf), words_sub) {
        return false;
    }
    if sf.element() == FieldType::Integer && !words_sub {
        return false;
    }
    to_narrows(sub, sup, input)
}

/// Check `field_meet` across all declarations reaching a multi-parent kind
/// (#1814): one declaration must narrow every other, else emit a fault naming
/// two conflicting declarations with their files and lines.
pub(super) fn check_field_meet(s: &mut Sink<'_>, e: &Ent<'_, Kind>, input: &Input<'_>) {
    let above = ancestors(e, input);
    if e.decl.is_a.len() <= 1 && !above.iter().any(|p| p.decl.is_a.len() > 1) {
        return;
    }
    for key in all_field_keys(e, &above) {
        let decls = decls_of_key(e, &above, key);
        if decls.len() < 2 {
            continue;
        }
        let m = decls.len();
        let matrix = narrowing_matrix(&decls, input);
        if field_meet(m, &matrix).is_some() {
            continue;
        }
        let (a, b) = find_conflict_pair(m, &matrix);
        let (a_ent, a_f) = decls[a];
        let (b_ent, b_f) = decls[b];
        let span = e
            .decl
            .fields
            .iter()
            .find(|f| f.key.value == key)
            .map(|f| f.header)
            .or_else(|| e.decl.is_a.first().map(|p| p.span));
        let why = format!(
            "field `{key}` has no single narrowing declaration: kind {:?} and kind {:?} do not agree",
            a_ent.qname, b_ent.qname
        );
        let d = s.push(Severity::Error, "value.conflict", span, why);
        d.label = "conflicting field declarations".into();
        d.help = Some(format!(
            "declare `[field.{key}]` on {:?} that narrows both",
            e.qname
        ));
        d.notes.push(format!(
            "kind {:?} declares `{key}` at {}",
            a_ent.qname,
            whence(a_ent, a_f.header)
        ));
        d.notes.push(format!(
            "kind {:?} declares `{key}` at {}",
            b_ent.qname,
            whence(b_ent, b_f.header)
        ));
    }
}

pub(super) fn has_meet_conflict(
    e: &Ent<'_, Kind>,
    above: &[&Ent<'_, Kind>],
    input: &Input<'_>,
) -> bool {
    for key in all_field_keys(e, above) {
        let decls = decls_of_key(e, above, key);
        if decls.len() < 2 {
            continue;
        }
        let matrix = narrowing_matrix(&decls, input);
        if field_meet(decls.len(), &matrix).is_none() {
            return true;
        }
    }
    false
}

fn all_field_keys<'a>(e: &'a Ent<'a, Kind>, above: &[&'a Ent<'a, Kind>]) -> BTreeSet<&'a str> {
    let mut keys = BTreeSet::new();
    for ent in std::iter::once(e).chain(above.iter().copied()) {
        for f in &ent.decl.fields {
            keys.insert(f.key.value.as_str());
        }
    }
    keys
}

fn decls_of_key<'a>(
    e: &'a Ent<'a, Kind>,
    above: &[&'a Ent<'a, Kind>],
    key: &str,
) -> Vec<(&'a Ent<'a, Kind>, &'a FieldDecl)> {
    std::iter::once(e)
        .chain(above.iter().copied())
        .filter_map(|ent| {
            let f = ent.decl.fields.iter().find(|f| f.key.value == key)?;
            Some((ent, f))
        })
        .collect()
}

fn narrowing_matrix(decls: &[(&Ent<'_, Kind>, &FieldDecl)], input: &Input<'_>) -> Vec<bool> {
    let m = decls.len();
    let mut matrix = vec![false; m * m];
    for i in 0..m {
        for j in 0..m {
            matrix[i * m + j] = decl_narrows(decls[i], decls[j], input);
        }
    }
    matrix
}

fn find_conflict_pair(m: usize, matrix: &[bool]) -> (usize, usize) {
    for i in 0..m {
        for j in (i + 1)..m {
            if !matrix[i * m + j] && !matrix[j * m + i] {
                return (i, j);
            }
        }
    }
    for i in 0..m {
        for j in (i + 1)..m {
            if !matrix[i * m + j] || !matrix[j * m + i] {
                return (i, j);
            }
        }
    }
    (0, 1)
}
