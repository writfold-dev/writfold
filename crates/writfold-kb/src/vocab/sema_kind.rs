//! The passes over a kind (#291, with #283): its `is_a` names a declared
//! kind and closes no loop; each field's `type`, `enum` and bounds agree;
//! a field a parent also declares keeps its type and takes only the
//! parent's `enum` values; `required` names a declared field. Faults are
//! errors, but for `required`, which is a warning.
use super::names::Found;
use super::sema::{Ent, Input, ambiguous, undefined, whence};
use super::{Allowed, FieldDecl, FieldType, Kind};
use crate::defs::{Sink, Spanned};
use writfold_core::diag::Severity;

pub(super) fn kind(s: &mut Sink<'_>, e: &Ent<'_, Kind>, input: &Input<'_>) {
    let k = e.decl;
    if let Some(parent) = &k.is_a {
        parent_ref(s, e, parent, input);
        looped(s, e, input);
    }
    lifecycle_conflict(s, e, input);
    for f in &k.fields {
        own(s, f);
        inherited(s, f, (e, input));
    }
    required(s, e, input);
}

/// `is_a` names one declared kind: not none, not several.
fn parent_ref(s: &mut Sink<'_>, e: &Ent<'_, Kind>, parent: &Spanned<String>, input: &Input<'_>) {
    let known: Vec<&str> = (input.names.kind_choices().into_iter())
        .filter(|n| *n != e.qname)
        .collect();
    let all = input.names.kind_choices();
    let at = (e.ns(), known.as_slice());
    match input.names.kind(e.ns(), &parent.value) {
        Found::One(_) => {}
        Found::Missing => undefined(
            s,
            Some(parent.span),
            ("kind", &parent.value, super::KINDS),
            at,
        ),
        Found::Many(m) => {
            let listed: Vec<&str> = m.iter().filter_map(|i| all.get(*i).copied()).collect();
            ambiguous(s, Some(parent.span), ("kind", &parent.value), &listed);
        }
    }
}

/// The kinds `e` is a subkind of, nearest first; it stops at a name that
/// is not declared, or that it has seen.
fn ancestors<'i, 'a>(e: &Ent<'a, Kind>, input: &'i Input<'a>) -> Vec<&'i Ent<'a, Kind>> {
    let mut out: Vec<&Ent<'_, Kind>> = Vec::new();
    let mut at = e.ns().to_owned();
    let mut next = e.decl.is_a.as_ref().map(|p| p.value.as_str());
    while let Some(name) = next {
        let found = input.kind(&at, name);
        let Some(parent) = found.filter(|p| p.qname != e.qname) else {
            break;
        };
        if out.iter().any(|o| o.qname == parent.qname) {
            break;
        }
        out.push(parent);
        at = parent.ns().to_owned();
        next = parent.decl.is_a.as_ref().map(|p| p.value.as_str());
    }
    out
}

/// A kind that names a lifecycle other than the one a kind above it
/// names (a subkind takes its parent's, owner question 3 of #320).
fn lifecycle_conflict(s: &mut Sink<'_>, e: &Ent<'_, Kind>, input: &Input<'_>) {
    let (Some(mine), Some(at)) = (&e.decl.lifecycle, e.decl.lifecycle_at) else {
        return;
    };
    let all = input.names.lifecycle_choices();
    let qualified = |ns: &str, name: &str| match input.names.lifecycle(ns, name) {
        Found::One(i) => all.get(i).map(|q| (*q).to_owned()),
        _ => None,
    };
    let Some(mine_q) = qualified(e.ns(), mine) else {
        return;
    };
    for parent in ancestors(e, input) {
        let Some(theirs) = &parent.decl.lifecycle else {
            continue;
        };
        let Some(theirs_q) = qualified(parent.ns(), theirs) else {
            return;
        };
        if theirs_q != mine_q {
            let why = format!(
                "kind {:?} names lifecycle {mine_q:?}, and kind {:?} above it names {theirs_q:?}",
                e.qname, parent.qname
            );
            let d = s.push(Severity::Error, "value.conflict", Some(at), why);
            d.label = "a subkind takes its parent's lifecycle".into();
            d.help = Some(format!(
                "remove `lifecycle`, or write lifecycle = \"{theirs}\""
            ));
        }
        return;
    }
}

/// An `is_a` that leads back to the kind: reported once, in the file of
/// the loop's first name, naming the whole loop.
fn looped(s: &mut Sink<'_>, e: &Ent<'_, Kind>, input: &Input<'_>) {
    let Some(first) = &e.decl.is_a else { return };
    let mut path = vec![e.qname.clone()];
    let mut at = e.ns().to_owned();
    let mut next = first.value.clone();
    loop {
        let Some(parent) = input.kind(&at, &next) else {
            return;
        };
        if parent.qname == e.qname {
            break;
        }
        if path.contains(&parent.qname) {
            return;
        }
        path.push(parent.qname.clone());
        at = parent.ns().to_owned();
        match &parent.decl.is_a {
            Some(p) => next = p.value.clone(),
            None => return,
        }
    }
    if path.iter().any(|n| *n < e.qname) {
        return;
    }
    let mut shown = path.join(" -> ");
    shown.push_str(" -> ");
    shown.push_str(&e.qname);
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
    bounds(s, f, (g, pname, &at));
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
        if let Some(near) = writfold_core::diag::suggest::did_you_mean(
            &writfold_core::diag::suggest::suggest(name, &declared),
            '`',
        ) {
            d.notes.push(near);
        }
    }
}
