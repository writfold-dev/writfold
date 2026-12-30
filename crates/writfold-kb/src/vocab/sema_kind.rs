//! The passes over a kind (#291, with #283): its `is_a` names a declared
//! kind and closes no loop; each field's `type`, `enum` and bounds agree;
//! a field a parent also declares keeps its type and takes only the
//! parent's `enum` values; `required` names a declared field. Faults are
//! errors, but for `required`, which is a warning.
use super::sema::{Ent, Input, whence};
use super::wf_render::Cx;
use super::{Allowed, FieldDecl, FieldType, Format, Kind};
use crate::defs::{Sink, Spanned};
use writfold_sources::diag::{Severity, Span};

pub(super) fn kind(s: &mut Sink<'_>, e: &Ent<'_, Kind>, cx: &Cx<'_, '_, '_>) {
    let (k, input) = (e.decl, cx.input);
    super::sema_graph::check_lifecycle(s, e, cx);
    super::sema_builtin::check_builtin_extension(s, e);
    for f in &k.fields {
        own(s, f);
        super::sema_field::own(s, f, (e, input));
        inherited(s, f, (e, input));
    }
    super::sema_meet::check_field_meet(s, e, input);
    required(s, e, input);
}

/// The kinds `e` is a subkind of, ordered by `(distance, qname)` (`parents_any_order`).
pub(super) fn ancestors<'i, 'a>(e: &Ent<'a, Kind>, input: &'i Input<'a>) -> Vec<&'i Ent<'a, Kind>> {
    super::sema_graph::ancestors(e, input)
}

fn word(ty: FieldType) -> String {
    format!("`{}`", ty.word())
}

/// What one field says of itself: `enum` values of its type, bounds on
/// an integer, `minimum` not above `maximum`.
fn own(s: &mut Sink<'_>, f: &FieldDecl) {
    let ty = f.element();
    let key = &f.key.value;
    for a in f.allowed.iter().flatten() {
        let help = match (&a.value, ty) {
            (Allowed::Text(_), FieldType::String) | (Allowed::Int(_), FieldType::Integer) => {
                continue;
            }
            (Allowed::Text(t), FieldType::Integer) if t.parse::<i64>().is_ok() => {
                format!("write {t} without quotes")
            }
            (Allowed::Int(n), FieldType::String) => format!("write \"{n}\" in quotes"),
            (_, FieldType::Boolean) => "remove `enum`: a boolean is true or false".to_owned(),
            (_, FieldType::Ref) => "remove `enum`: `to` says which assets fit".to_owned(),
            _ => "write integers, or change `type` to \"string\"".to_owned(),
        };
        let why = format!(
            "field `{key}` is {} but `enum` lists {}",
            word(ty),
            a.value.shown()
        );
        let d = s.push(Severity::Error, "value.conflict", Some(a.span), why);
        d.label = "does not match `type`".into();
        d.help = Some(help);
        // One report a field: the one change fixes every value.
        break;
    }
    format(s, f);
    for (name, bound) in [("minimum", &f.minimum), ("maximum", &f.maximum)] {
        if let (Some(b), false) = (bound, ty == FieldType::Integer) {
            let why = format!(
                "`{name}` bounds an integer, and field `{key}` is {}",
                word(ty)
            );
            let d = s.push(Severity::Error, "value.conflict", Some(b.span), why);
            d.label = "not an integer field".into();
            d.help = Some(format!("remove `{name}`, or write type = \"integer\""));
        }
    }
}

/// `format` goes with a string, and every `enum` word has it.
fn format(s: &mut Sink<'_>, f: &FieldDecl) {
    let Some(form) = &f.format else { return };
    let (key, word_of) = (&f.key.value, form.value.word());
    if f.element() != FieldType::String {
        let why = format!(
            "`format` is of a string, and field `{key}` is {}",
            word(f.element())
        );
        let d = s.push(Severity::Error, "value.conflict", Some(form.span), why);
        d.label = "not a string field".into();
        d.help = Some("remove `format`, or write type = \"string\"".into());
        return;
    }
    for a in f.allowed.iter().flatten() {
        let Allowed::Text(text) = &a.value else {
            continue;
        };
        if form.value.holds(text) {
            continue;
        }
        let why = format!(
            "field `{key}` has format `{word_of}`, and `enum` lists {}",
            a.value.shown()
        );
        let d = s.push(Severity::Error, "value.conflict", Some(a.span), why);
        d.label = format!("not {}", form.value.takes());
        d.help = Some("change the value, or remove `format`".into());
    }
}

/// A field the nearest parent that declares it also declares: the same
/// type, and only the parent's `enum` values; bounds that leave no
/// integer (with the parent's) are a warning.
fn inherited(s: &mut Sink<'_>, f: &FieldDecl, (e, input): (&Ent<'_, Kind>, &Input<'_>)) {
    let key = &f.key.value;
    let found = ancestors(e, input).into_iter().find_map(|p| {
        let same = p.decl.fields.iter().find(|g| g.key.value == *key);
        same.map(|g| (p, g))
    });
    let Some((parent, g)) = found else { return };
    let at = whence(parent, g.ty.span);
    let pname = &parent.qname;
    if g.ty.value != f.ty.value {
        let why = format!(
            "field `{key}` is {} here, and {} in kind {pname:?}",
            word(f.ty.value),
            word(g.ty.value),
        );
        let d = s.push(Severity::Error, "value.conflict", Some(f.ty.span), why);
        d.label = "a subkind keeps its parent's type".into();
        d.help = Some(format!("write type = \"{}\"", g.ty.value.word()));
        d.notes.push(format!("the parent declares it at {at}"));
        return;
    }
    if !super::sema_field::inherited(s, f, (e, input), (g, parent, &at)) {
        return;
    }
    bounds(s, f, (g, pname, &at));
    form_and_null(s, f, (g, pname, &at));
    let Some(theirs) = &g.allowed else { return };
    for a in f.allowed.iter().flatten().filter(|a| !listed(theirs, a)) {
        let all: Vec<String> = theirs.iter().map(|t| t.value.shown()).collect();
        let why = format!(
            "field `{key}` lists {}, which kind {pname:?} does not allow",
            a.value.shown(),
        );
        let d = s.push(Severity::Error, "value.conflict", Some(a.span), why);
        d.label = "outside the parent's `enum`".into();
        d.help = Some(format!(
            "write one of {}, or add it to the parent's `enum`",
            all.join(", ")
        ));
        d.notes.push(format!("the parent's `enum` is at {at}"));
    }
}

/// A subkind keeps its parent's `format`, and allows `null` only where the
/// parent does: the parent's table still judges the value.
fn form_and_null(s: &mut Sink<'_>, f: &FieldDecl, (g, pname, at): (&FieldDecl, &str, &str)) {
    let key = &f.key.value;
    let (mine, theirs) = (&f.format, &g.format);
    if mine.as_ref().map(|m| m.value) != theirs.as_ref().map(|t| t.value) {
        let span = mine.as_ref().map_or(f.header, |m| m.span);
        let shown = |form: &Option<Spanned<Format>>| match form {
            Some(form) => format!("`format` `{}`", form.value.word()),
            None => "no `format`".to_owned(),
        };
        let why = format!(
            "field `{key}` has {} here, and {} in kind {pname:?}",
            shown(mine),
            shown(theirs),
        );
        let d = s.push(Severity::Error, "value.conflict", Some(span), why);
        d.label = "a subkind keeps its parent's format".into();
        d.help = Some(match theirs {
            Some(t) => format!("write format = \"{}\"", t.value.word()),
            None => "remove `format`, or add it to the parent's table".into(),
        });
        d.notes
            .push(format!("the parent declares the field at {at}"));
    }
    if let (Some(span), None) = (f.nullable, g.nullable) {
        let why = format!("field `{key}` allows null here, and kind {pname:?} does not");
        let d = s.push(Severity::Error, "value.conflict", Some(span), why);
        d.label = "wider than the parent".into();
        d.help = Some("remove `nullable`, or add it to the parent's table".into());
        d.notes
            .push(format!("the parent declares the field at {at}"));
    }
}

/// A `minimum` above the parent's `maximum`, or a `maximum` below the
/// parent's `minimum`: no integer is both (a warning, owner question 8
/// of #320; a contradiction inside one file is an error).
fn bounds(s: &mut Sink<'_>, f: &FieldDecl, (g, pname, at): (&FieldDecl, &str, &str)) {
    let key = &f.key.value;
    let crossed = [
        (&f.minimum, &g.maximum, "minimum", "maximum", "above"),
        (&f.maximum, &g.minimum, "maximum", "minimum", "below"),
    ];
    for (mine, theirs, name, other, side) in crossed {
        let (Some(m), Some(t)) = (mine, theirs) else {
            continue;
        };
        let out = match side {
            "above" => m.value > t.value,
            _ => m.value < t.value,
        };
        if out {
            let why = format!(
                "`{name}` {} is {side} the `{other}` {} of kind {pname:?}, so no integer fits field `{key}`",
                m.value, t.value
            );
            let d = s.push(Severity::Warning, "value.unmeetable", Some(m.span), why);
            d.label = format!("{side} the parent's `{other}`");
            d.help = Some(format!("change `{name}`, or the parent's `{other}`"));
            d.notes.push(format!("the parent declares it at {at}"));
        }
    }
}

fn listed(parent: &[Spanned<Allowed>], a: &Spanned<Allowed>) -> bool {
    parent.iter().any(|p| p.value == a.value)
}

/// `required` names a key no field declares, in a kind that declares
/// fields (its own, or a parent's).
fn required(s: &mut Sink<'_>, e: &Ent<'_, Kind>, input: &Input<'_>) {
    let k = e.decl;
    nullable_required(s, e, input);
    let mut declared: Vec<&str> = k.fields.iter().map(|f| f.key.value.as_str()).collect();
    for p in ancestors(e, input) {
        declared.extend(p.decl.fields.iter().map(|f| f.key.value.as_str()));
    }
    declared.sort_unstable();
    declared.dedup();
    if declared.is_empty() {
        return;
    }
    for (name, span) in k.required.iter().zip(&k.required_at) {
        if declared.contains(&name.as_str()) {
            continue;
        }
        let why = format!("`required` names {name:?}, which no `[field.*]` declares");
        let d = s.push(Severity::Warning, "ref.undefined", Some(*span), why);
        d.label = "no field of this name".into();
        d.help = Some(format!(
            "add a `[field.{name}]` table, or remove {name:?} from `required`"
        ));
        if let Some(near) = writfold_sources::diag::suggest::did_you_mean(
            &writfold_sources::diag::suggest::suggest(name, &declared),
            '`',
        ) {
            d.notes.push(near);
        }
    }
}

/// `required` naming a field that allows `null`, in either order along the
/// chain: `null` never meets `required` (a warning).
fn nullable_required(s: &mut Sink<'_>, e: &Ent<'_, Kind>, input: &Input<'_>) {
    let above = ancestors(e, input);
    let chain = || std::iter::once(e.decl).chain(above.iter().map(|p| p.decl));
    let allows = |name: &String| {
        chain().any(|k| {
            let nullable = |f: &FieldDecl| f.key.value == *name && f.nullable.is_some();
            k.fields.iter().any(nullable)
        })
    };
    let own = e.decl.required.iter().zip(&e.decl.required_at);
    let mut found: Vec<(&str, Span)> = own
        .filter(|(name, _)| allows(name))
        .map(|(name, span)| (name.as_str(), *span))
        .collect();
    for f in &e.decl.fields {
        let name = &f.key.value;
        let asked = above.iter().any(|p| p.decl.required.contains(name));
        if let (Some(span), true) = (f.nullable, asked) {
            found.push((name, span));
        }
    }
    for (name, span) in found {
        let why = "`required` names a nullable field; `null` never meets `required`".to_owned();
        let d = s.push(Severity::Warning, "value.conflict", Some(span), why);
        d.label = format!("{name:?} is required and nullable");
        d.help = Some("remove `nullable`, or take the key out of `required`".into());
    }
}
