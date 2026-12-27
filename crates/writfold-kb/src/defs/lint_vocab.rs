//! `kb lint` of the whole vocabulary (#276, #291): the files that parsed
//! are handed to [`crate::vocab::sema`], which checks the names they use
//! and what the files say together. A name whose file exists but has
//! errors is not reported again. (The faults inside one file, such as an
//! edge out of a final state, are the readers': [`crate::vocab::decl`],
//! [`crate::vocab::decl_life`].)
use super::lint::{File, Kind};
use crate::vocab::sema::{Ent, Input};
use crate::vocab::{decl, decl_life};
use writfold_core::diag::Report;

fn clean(f: &File) -> bool {
    !writfold_core::diag::blocks(f.report.errors(), 0, false)
}

/// The short name of a file: its stem is qualified (`infra/service`).
fn short(f: &File) -> &str {
    crate::vocab::names::split(&f.stem).1
}

fn ent<'a, T>((f, d): &'a (&'a File, T)) -> Ent<'a, T> {
    Ent {
        qname: f.stem.clone(),
        shown: f.shown.as_str(),
        text: f.text.as_str(),
        decl: d,
    }
}

/// Every fault among the vocabulary files of `all`.
pub fn check(all: &[File]) -> Report {
    let of = |kind: Kind| all.iter().filter(move |f| f.kind == kind);
    let stems = |kind: Kind| of(kind).map(|f| f.stem.clone()).collect();
    let names = crate::vocab::sema::Names {
        kinds: stems(Kind::VocabKind),
        lifecycles: stems(Kind::VocabLifecycle),
        // Lint reports a folder it cannot list as a problem of its own.
        ..Default::default()
    };
    // Each parsed once more, so the declarations outlive the pass.
    let kinds: Vec<_> = of(Kind::VocabKind)
        .filter(|f| clean(f))
        .filter_map(|f| Some((f, decl::kind(&f.text, short(f), &f.shown).ok()?)))
        .collect();
    let relations: Vec<_> = of(Kind::VocabRelation)
        .filter(|f| clean(f))
        .filter_map(|f| Some((f, decl::relation(&f.text, short(f), &f.shown).ok()?)))
        .collect();
    let lifecycles: Vec<_> = of(Kind::VocabLifecycle)
        .filter(|f| clean(f))
        .filter_map(|f| Some((f, decl_life::lifecycle(&f.text, short(f), &f.shown).ok()?)))
        .collect();
    let input = Input {
        kinds: kinds.iter().map(ent).collect(),
        relations: relations.iter().map(ent).collect(),
        lifecycles: lifecycles.iter().map(ent).collect(),
        names,
    };
    crate::vocab::sema::check(&input)
}
