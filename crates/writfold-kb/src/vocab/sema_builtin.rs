//! Built-in record kind extension checks (#1763), backed by the proved kernels
//! [`writfold_core::vocab::graph::extension_valid`] and
//! [`writfold_core::vocab::graph::shape_narrows`].
use super::builtin::{self, BuiltinField, BuiltinKind};
use super::sema::{Ent, Input};
use super::sema_meet::field_shape;
use super::{Allowed, FieldDecl, FieldType, Kind};
use crate::defs::Sink;
use writfold_core::vocab::Shape;
use writfold_core::vocab::graph::{extension_valid, shape_narrows};
use writfold_sources::diag::Severity;

fn builtin_field_shape(b: &BuiltinField) -> Shape {
    match b.ty {
        FieldType::String if !b.allowed.is_empty() => Shape::OneOf,
        FieldType::String | FieldType::Ref | FieldType::List => Shape::Text,
        FieldType::Integer => Shape::Int(None, None),
        FieldType::Boolean => Shape::Bool,
    }
}

fn builtin_field_narrows(f: &FieldDecl, b: &BuiltinField) -> bool {
    if f.ty.value != b.ty || f.element() != b.ty {
        return false;
    }
    if f.nullable.is_some() {
        return false;
    }
    if let Some(form) = b.format
        && f.format.as_ref().map(|x| x.value) != Some(form)
    {
        return false;
    }
    let words_sub = match (b.allowed.is_empty(), &f.allowed) {
        (true, _) => true,
        (false, None) => false,
        (false, Some(sub)) => sub.iter().all(|a| match &a.value {
            Allowed::Text(t) => b.allowed.contains(&t.as_str()),
            Allowed::Int(_) => false,
        }),
    };
    shape_narrows(&field_shape(f), &builtin_field_shape(b), words_sub)
}

/// Check that a project declaration extending a built-in record kind only
/// narrows it (`extension_valid`, #1763).
pub(super) fn check_builtin_extension(s: &mut Sink<'_>, e: &Ent<'_, Kind>) {
    let Some(base) = builtin::find(&e.qname) else {
        return;
    };
    let changes_lifecycle = base.lifecycle.is_some() && e.decl.lifecycle.is_some();
    let mut bad_fields: Vec<(&FieldDecl, &BuiltinField)> = Vec::new();
    for f in &e.decl.fields {
        if let Some(bf) = base.fields.iter().find(|bf| bf.key == f.key.value)
            && !builtin_field_narrows(f, bf)
        {
            bad_fields.push((f, bf));
        }
    }
    if extension_valid(true, bad_fields.is_empty(), changes_lifecycle) {
        return;
    }
    if changes_lifecycle {
        report_builtin_lifecycle(s, e, base);
    }
    for (f, bf) in bad_fields {
        report_builtin_field(s, f, bf, base);
    }
}

/// Whether any built-in extension in `input` fails `extension_valid`.
pub(super) fn has_builtin_fault(input: &Input<'_>) -> bool {
    for e in &input.kinds {
        if let Some(base) = builtin::find(&e.qname) {
            let changes_lifecycle = base.lifecycle.is_some() && e.decl.lifecycle.is_some();
            let all_narrow = e.decl.fields.iter().all(|f| {
                base.fields
                    .iter()
                    .find(|bf| bf.key == f.key.value)
                    .is_none_or(|bf| builtin_field_narrows(f, bf))
            });
            if !extension_valid(true, all_narrow, changes_lifecycle) {
                return true;
            }
        }
    }
    false
}

fn report_builtin_lifecycle(s: &mut Sink<'_>, e: &Ent<'_, Kind>, base: &BuiltinKind) {
    let why = format!(
        "kind {:?} cannot change the built-in lifecycle of built-in kind {:?}",
        e.qname, base.name
    );
    let d = s.push(Severity::Error, "value.conflict", e.decl.lifecycle_at, why);
    d.label = "changes built-in lifecycle".into();
    d.help = Some("remove `lifecycle`: built-in lifecycles cannot be replaced".into());
    d.notes.push(format!(
        "built-in kind {:?} has states: {}",
        base.name,
        base.states.join(", ")
    ));
}

fn report_builtin_field(s: &mut Sink<'_>, f: &FieldDecl, bf: &BuiltinField, base: &BuiltinKind) {
    let key = &f.key.value;
    let (why, span, help) = if f.ty.value != bf.ty {
        (
            format!(
                "field `{key}` is `{}` here, and `{}` in built-in kind {:?}",
                f.ty.value.word(),
                bf.ty.word(),
                base.name
            ),
            f.ty.span,
            format!("write type = \"{}\"", bf.ty.word()),
        )
    } else if !bf.allowed.is_empty() {
        (
            format!(
                "field `{key}` widens the built-in `enum` of built-in kind {:?}",
                base.name
            ),
            f.header,
            format!("narrow `enum` to values in {}", bf.allowed.join(", ")),
        )
    } else {
        (
            format!(
                "field `{key}` widens built-in field `{key}` of built-in kind {:?}",
                base.name
            ),
            f.header,
            format!("keep the built-in shape of `{key}`"),
        )
    };
    let d = s.push(Severity::Error, "value.conflict", Some(span), why);
    d.label = "widens built-in field".into();
    d.help = Some(help);
    d.notes.push(format!(
        "built-in kind {:?} declares `{key}` as `{}`",
        base.name,
        bf.ty.word()
    ));
}
