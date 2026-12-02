//! The passes over a kind (#291, with #283): its `is_a` names a declared
//! kind and closes no loop; each field's `type`, `enum` and bounds agree;
//! a field a parent also declares keeps its type and takes only the
//! parent's `enum` values; `required` names a declared field. Faults are
//! errors, but for `required`, which is a warning.
use super::sema::{Ent, Input, undefined, whence};
use super::{Allowed, FieldDecl, FieldType, Kind};
use crate::defs::{Sink, Spanned};
use writfold_core::diag::Severity;

pub(super) fn kind(s: &mut Sink<'_>, e: &Ent<'_, Kind>, input: &Input<'_>) {
    let k = e.decl;
    if let Some(parent) = &k.is_a {
        if !input.names.has_kind(&parent.value) {
            let known: Vec<&str> = input
                .names
                .kind_choices()
                .into_iter()
                .filter(|n| *n != k.name)
                .collect();
            let dir = super::KINDS;
            undefined(s, Some(parent.span), ("kind", &parent.value, dir), &known);
        }
        looped(s, k, input);
    }
    for f in &k.fields {
        own(s, f);
        inherited(s, f, (k, input));
    }
    required(s, k, input);
}

/// The kinds `k` is a subkind of, nearest first; it stops at a name that
/// is not declared, or that it has seen.
fn ancestors<'i, 'a>(k: &Kind, input: &'i Input<'a>) -> Vec<&'i Ent<'a, Kind>> {
    let mut out: Vec<&Ent<'_, Kind>> = Vec::new();
    let mut next = k.is_a.as_ref().map(|p| p.value.as_str());
    while let Some(name) = next {
        let found = input.kind(name);
        let Some(parent) = found.filter(|p| p.decl.name != k.name) else {
            break;
        };
        if out.iter().any(|o| o.decl.name == parent.decl.name) {
            break;
        }
        out.push(parent);
        next = parent.decl.is_a.as_ref().map(|p| p.value.as_str());
    }
    out
}

/// An `is_a` that leads back to the kind: reported once, in the file of
/// the loop's first name, naming the whole loop.
fn looped(s: &mut Sink<'_>, k: &Kind, input: &Input<'_>) {
    let Some(first) = &k.is_a else { return };
    let mut path = vec![k.name.clone()];
    let mut next = first.value.clone();
    loop {
        if next == k.name {
            break;
        }
        if path.contains(&next) {
            return;
        }
        let Some(parent) = input.kind(&next) else {
            return;
        };
        path.push(next);
        match &parent.decl.is_a {
            Some(p) => next = p.value.clone(),
            None => return,
        }
    }
    if path.iter().any(|n| *n < k.name) {
        return;
    }
    let mut shown = path.join(" -> ");
    shown.push_str(" -> ");
    shown.push_str(&k.name);
    let why = format!("`is_a` makes a loop: {shown}");
    let d = s.push(Severity::Error, "ref.cycle", Some(first.span), why);
    d.label = "closes a loop".into();
    d.help = Some("remove the `is_a` line of one kind in the loop".into());
}

fn word(ty: FieldType) -> String {
    format!("`{}`", ty.word())
}

/// What one field says of itself: `enum` values of its type, bounds on
/// an integer, `minimum` not above `maximum`.
fn own(s: &mut Sink<'_>, f: &FieldDecl) {
    let ty = f.ty.value;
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
    if let (Some(low), Some(high)) = (&f.minimum, &f.maximum)
        && low.value > high.value
    {
        let line = s.at(high.span).line;
        let why = format!(
            "`minimum` {} is above `maximum` {} in field `{key}`",
            low.value, high.value
        );
        let d = s.push(Severity::Error, "value.conflict", Some(low.span), why);
        d.label = "above the maximum".into();
        d.help = Some(format!(
            "write a `minimum` of at most {}, or raise `maximum`",
            high.value
        ));
        d.notes.push(format!("`maximum` is on line {line}"));
    }
}

/// A field the nearest parent that declares it also declares: the same
/// type, and only the parent's `enum` values.
fn inherited(s: &mut Sink<'_>, f: &FieldDecl, (k, input): (&Kind, &Input<'_>)) {
    let key = &f.key.value;
    let found = ancestors(k, input).into_iter().find_map(|p| {
        let same = p.decl.fields.iter().find(|g| g.key.value == *key);
        same.map(|g| (p, g))
    });
    let Some((parent, g)) = found else { return };
    let at = whence(parent, g.ty.span);
    if g.ty.value != f.ty.value {
        let why = format!(
            "field `{key}` is {} here, and {} in kind {:?}",
            word(f.ty.value),
            word(g.ty.value),
            parent.decl.name
        );
        let d = s.push(Severity::Error, "value.conflict", Some(f.ty.span), why);
        d.label = "a subkind keeps its parent's type".into();
        d.help = Some(format!("write type = \"{}\"", g.ty.value.word()));
        d.notes.push(format!("the parent declares it at {at}"));
        return;
    }
    let Some(theirs) = &g.allowed else { return };
    for a in f.allowed.iter().flatten().filter(|a| !listed(theirs, a)) {
        let all: Vec<String> = theirs.iter().map(|t| t.value.shown()).collect();
        let why = format!(
            "field `{key}` lists {}, which kind {:?} does not allow",
            a.value.shown(),
            parent.decl.name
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

fn listed(parent: &[Spanned<Allowed>], a: &Spanned<Allowed>) -> bool {
    parent.iter().any(|p| p.value == a.value)
}

/// `required` names a key no field declares, in a kind that declares
/// fields (its own, or a parent's).
fn required(s: &mut Sink<'_>, k: &Kind, input: &Input<'_>) {
    let mut declared: Vec<&str> = k.fields.iter().map(|f| f.key.value.as_str()).collect();
    for p in ancestors(k, input) {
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
        if let Some(near) = writfold_core::diag::suggest::did_you_mean(
            &writfold_core::diag::suggest::suggest(name, &declared),
            '`',
        ) {
            d.notes.push(near);
        }
    }
}
