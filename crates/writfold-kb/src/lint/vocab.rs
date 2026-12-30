//! `kb lint` of the whole vocabulary (#276, #291, #1815, #1759): checks `.vocab`
//! files (syntax, lowering, cross-declaration well-formedness, rule static types,
//! and rule plan cost `policy.cost` > 10M against the KB's record counts), and
//! also checks legacy TOML vocabulary files if present.
use super::{File, Kind};
use crate::defs::{Origin, Problem};
use crate::vocab::sema::{Ent, Input};
use crate::vocab::{DIR, decl, decl_life, rule_compile};
use std::collections::BTreeMap;
use std::path::Path;
use writfold_sources::diag::Report;

fn clean(f: &File) -> bool {
    !writfold_core::diag::blocks(f.report.errors(), 0, false)
}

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

/// Discover and parse `.writfold/vocabulary/**/*.vocab` files for `kb lint`.
pub fn vocab_files(top: &Path, prefix: &str) -> Vec<File> {
    let mut out = Vec::new();
    let paths = crate::vocab::fmt_cmd::collect_vocab_files(top);
    for rel in paths {
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let shown = format!("{prefix}{rel_str}");
        let full = top.join(&rel);
        let dir = full.parent().unwrap_or(top).to_path_buf();
        let stem = rel_str
            .strip_prefix(&format!("{DIR}/"))
            .unwrap_or(&rel_str)
            .trim_end_matches(".vocab")
            .to_owned();
        let (text, report) = match crate::defs::read_text(&full, &shown) {
            Ok(text) => {
                let mut report = check_one_vocab(&text, &shown);
                if report.sources.is_empty() {
                    report.sources.push(writfold_sources::diag::Source {
                        file: shown.clone(),
                        text: text.clone(),
                    });
                }
                (text, report)
            }
            Err(Problem { report, .. }) => (String::new(), report),
        };
        out.push(File {
            kind: Kind::VocabKind,
            origin: Origin::Kb,
            dir,
            stem,
            shown,
            text,
            report,
        });
    }
    out
}

fn check_one_vocab(text: &str, shown: &str) -> Report {
    crate::vocab::load_vocab::check_text(shown, text)
}

/// Every fault among the vocabulary files of `all` (legacy TOML pass).
pub fn check(all: &[File]) -> Report {
    let of = |kind: Kind| {
        all.iter()
            .filter(move |f| f.kind == kind && !f.shown.ends_with(".vocab"))
    };
    let stems = |kind: Kind| of(kind).map(|f| f.stem.clone()).collect();
    let names = crate::vocab::sema::Names {
        kinds: stems(Kind::VocabKind),
        lifecycles: stems(Kind::VocabLifecycle),
        ..Default::default()
    };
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

/// Full `.vocab` cross-declaration, rule type-check, and `policy.cost` pass over `kb`.
pub fn check_kb(kb: &Path) -> Report {
    if crate::vocab::fmt_cmd::collect_vocab_files(kb).is_empty() {
        return Report::default();
    }
    let Some(vocab) = crate::vocab::load(kb) else {
        return Report::default();
    };
    let mut report = Report::default();
    // Include only diagnostics not already emitted by `vocab_files()` (e.g. legacy TOML refusal
    // or directory listing failures), avoiding duplicate parse errors per `.vocab` file.
    for problem in vocab.problems() {
        if !problem.path.ends_with(".vocab") {
            report.extend(problem.report.clone());
        }
    }
    report.extend(crate::vocab::sema::of_vocabulary(&vocab));
    if vocab.rules.found() {
        let (total, by_kind) = count_assets_on_disk(kb);
        for file in &vocab.rules.files {
            let Ok(rule) = &file.value else { continue };
            let Ok(compiled) = rule_compile::compile(rule) else {
                continue;
            };
            let dom_sizes: Vec<usize> = compiled
                .dom_kinds
                .iter()
                .map(|opt| match opt {
                    None => total,
                    Some(k) => by_kind.get(k).copied().unwrap_or(0),
                })
                .collect();
            let _ = rule_compile::check_cost(rule, &file.text, &compiled, &dom_sizes, &mut report);
            if !report.sources.iter().any(|s| s.file == file.shown) {
                report.sources.push(writfold_sources::diag::Source {
                    file: file.shown.clone(),
                    text: file.text.clone(),
                });
            }
        }
    }
    report
}

fn count_assets_on_disk(kb: &Path) -> (usize, BTreeMap<String, usize>) {
    let mut total = 0usize;
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(kb.join("inventory/assets")) else {
        return (0, by_kind);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        total += 1;
        if let Ok(text) = crate::files::text(&path)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
            && let Some(k) = val.get("kind").and_then(serde_json::Value::as_str)
        {
            *by_kind.entry(k.to_owned()).or_insert(0) += 1;
        }
    }
    (total, by_kind)
}
