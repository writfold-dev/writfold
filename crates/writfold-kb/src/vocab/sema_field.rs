//! The passes over a field's `items` and `to` (#940): `items` goes with a
//! list, `to` with a `ref` value or item, a `to` kind is declared, and a
//! subkind keeps its parent's `items` and may only narrow `to`. All errors.
use super::names::Found;
use super::sema::{Ent, Input, ambiguous, undefined};
use super::sema_kind::ancestors;
use super::{FieldDecl, FieldType, KINDS, Kind};
use crate::defs::Sink;
use writfold_sources::diag::Severity;

/// What one field says of itself.
pub(super) fn own(s: &mut Sink<'_>, f: &FieldDecl, (e, input): (&Ent<'_, Kind>, &Input<'_>)) {
    let key = &f.key.value;
    if let (Some(items), false) = (&f.items, f.ty.value == FieldType::List) {
        let why = format!(
            "`items` is of a list, and field `{key}` is `{}`",
            f.ty.value.word()
        );
        let d = s.push(Severity::Error, "value.conflict", Some(items.span), why);
        d.label = "not a list field".into();
        d.help = Some("remove `items`, or write type = \"list\"".into());
    }
    let Some(to) = &f.to else { return };
    let span = to.spans.first().copied();
    if f.element() != FieldType::Ref {
        let why = format!(
            "`to` is of a ref, and field `{key}` is `{}`",
            f.element().word()
        );
        let d = s.push(Severity::Error, "value.conflict", span, why);
        d.label = "not a ref field".into();
        d.help = Some("remove `to`, or write type = \"ref\"".into());
        return;
    }
    let known = input.names.kind_choices();
    for (word, span) in to.words.iter().zip(&to.spans) {
        match input.names.kind(e.ns(), word) {
            Found::One(_) | Found::Unlisted => {}
            Found::Missing => undefined(s, Some(*span), ("kind", word, KINDS), (e.ns(), &known)),
            Found::Many(all) => {
                let all: Vec<&str> = all.iter().filter_map(|i| known.get(*i).copied()).collect();
                ambiguous(s, Some(*span), ("kind", word), &all);
            }
        }
    }
}

/// A field a parent also declares, its type the same: the same `items`,
/// and every `to` kind under one of the parent's. `false` when `items`
/// differ, so nothing else is compared.
pub(super) fn inherited(
    s: &mut Sink<'_>,
    f: &FieldDecl,
    (e, input): (&Ent<'_, Kind>, &Input<'_>),
    (g, parent, at): (&FieldDecl, &Ent<'_, Kind>, &str),
) -> bool {
    let (key, pname) = (&f.key.value, &parent.qname);
    let note = format!("the parent declares the field at {at}");
    if f.element() != g.element() {
        let span = f.items.as_ref().map_or(f.ty.span, |i| i.span);
        let why = format!(
            "field `{key}` lists `{}` here, and `{}` in kind {pname:?}",
            f.element().word(),
            g.element().word()
        );
        let d = s.push(Severity::Error, "value.conflict", Some(span), why);
        d.label = "a subkind keeps its parent's items".into();
        d.help = Some(format!("write items = \"{}\"", g.element().word()));
        d.notes.push(note);
        return false;
    }
    let Some(theirs) = &g.to else { return true };
    let allowed: Vec<&str> = (theirs.words.iter())
        .filter_map(|w| input.kind(parent.ns(), w))
        .map(|k| k.qname.as_str())
        .collect();
    let help = format!("write kinds under {}", theirs.words.join(", "));
    let Some(mine) = &f.to else {
        let why =
            format!("field `{key}` takes any asset here, and kind {pname:?} narrows it with `to`");
        let d = s.push(Severity::Error, "value.conflict", Some(f.ty.span), why);
        d.label = "wider than the parent".into();
        d.help = Some(help);
        d.notes.push(note);
        return true;
    };
    for (word, span) in mine.words.iter().zip(&mine.spans) {
        // A word that names no one kind is reported by `own`.
        let Some(k) = input.kind(e.ns(), word) else {
            continue;
        };
        let under = std::iter::once(k.qname.as_str())
            .chain(ancestors(k, input).iter().map(|p| p.qname.as_str()))
            .any(|name| allowed.contains(&name));
        if under {
            continue;
        }
        let why = format!("field `{key}` takes kind {word:?}, which kind {pname:?} does not");
        let d = s.push(Severity::Error, "value.conflict", Some(*span), why);
        d.label = "wider than the parent".into();
        d.help = Some(help.clone());
        d.notes.push(note.clone());
    }
    true
}
