//! `.vocab` directory walker and loader (#1815).
//!
//! Walks `.writfold/vocabulary/**/*.vocab` (subdirectories are namespaces) and
//! lowers every checked `.vocab` module into `Vocabulary`. Any legacy TOML
//! vocabulary file under `kinds/`, `relations/`, or `lifecycles/` is refused
//! with a diagnostic pointing to `writfold kb vocab fmt` (and `kb migrate`).
//! A fault anywhere in a `.vocab` file hides every declaration in it and drops
//! `whole` across all groups (law U, #1660).
use super::load::{Group, Parsed, Vocabulary};
use super::lower_vocab::{
    diag_report, lower_extend_kind, lower_kind, lower_lifecycle, lower_relation, lower_rule,
};
use super::{DIR, KIND_SCHEMA, KINDS, LIFECYCLE_SCHEMA, LIFECYCLES, RELATION_SCHEMA, RELATIONS};
use crate::defs::discover::{Lister, classify, unlisted};
use crate::defs::{Problem, Sink};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_records::vocab::ast::Decl;

/// Namespaces nest no deeper than this (a link loop ends here).
const DEEPEST: usize = 8;

/// Walk `.writfold/vocabulary` for `*.vocab` files and detect legacy TOML files.
struct WalkVocab {
    vocab_files: Vec<(String, String)>,
    toml_files: Vec<String>,
    unlisted: Vec<(String, String)>,
}

fn walk_vocab(root: &Path, lister: Lister) -> WalkVocab {
    let mut out = WalkVocab {
        vocab_files: Vec::new(),
        toml_files: Vec::new(),
        unlisted: Vec::new(),
    };
    walk_dir(root, DIR, "", lister, &mut out);
    out.vocab_files.sort();
    out.toml_files.sort();
    out
}

fn walk_dir(root: &Path, dir: &str, ns: &str, lister: Lister, out: &mut WalkVocab) {
    let shown = if ns.is_empty() {
        dir.to_owned()
    } else {
        format!("{dir}/{ns}")
    };
    let (_, names, why) = classify(&root.join(&shown), lister);
    if let Some(why) = why {
        out.unlisted.push((shown.clone(), why));
    }
    for name in names.into_iter().filter(|n| !n.starts_with('.')) {
        if name.ends_with(".vocab") {
            out.vocab_files.push((ns.to_owned(), name));
            continue;
        }
        let child_path = root.join(&shown).join(&name);
        let child_shown = format!("{shown}/{name}");
        match std::fs::metadata(&child_path) {
            Ok(meta) if meta.is_dir() => {
                if ns.is_empty() && matches!(name.as_str(), "kinds" | "relations" | "lifecycles") {
                    collect_legacy_toml(root, &child_shown, lister, out);
                    continue;
                }
                let depth = ns.split('/').filter(|s| !s.is_empty()).count();
                if depth >= DEEPEST || !super::names::is_namespace(&name) {
                    continue;
                }
                let inner = super::names::qualify(ns, &name);
                walk_dir(root, dir, &inner, lister, out);
            }
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => {
                out.unlisted.push((child_shown, why.to_string()));
            }
            _ => {}
        }
    }
}

fn collect_legacy_toml(root: &Path, dir: &str, lister: Lister, out: &mut WalkVocab) {
    let (_, names, why) = classify(&root.join(dir), lister);
    if let Some(why) = why {
        out.unlisted.push((dir.to_owned(), why));
    }
    for name in names.into_iter().filter(|n| !n.starts_with('.')) {
        let child = format!("{dir}/{name}");
        if name.ends_with(".toml") {
            out.toml_files.push(child);
            continue;
        }
        if std::fs::metadata(root.join(&child)).is_ok_and(|m| m.is_dir()) {
            collect_legacy_toml(root, &child, lister, out);
        }
    }
}

/// Load `.writfold/vocabulary/**/*.vocab` (refusing legacy TOML vocabularies).
pub fn load_vocab_with(root: &Path, lister: Lister) -> Option<Vocabulary> {
    let found = walk_vocab(root, lister);
    if found.vocab_files.is_empty() && found.toml_files.is_empty() && found.unlisted.is_empty() {
        return None;
    }
    let unlisted_prob = found
        .unlisted
        .first()
        .map(|(path, why)| unlisted(path, path, why));
    let unlisted_ns: Vec<String> = found
        .unlisted
        .iter()
        .map(|(path, _)| {
            path.strip_prefix(DIR)
                .unwrap_or(path)
                .trim_start_matches('/')
                .to_owned()
        })
        .collect();
    let mut kinds = empty_group(KINDS, KIND_SCHEMA, &unlisted_prob, &unlisted_ns);
    let mut relations = empty_group(RELATIONS, RELATION_SCHEMA, &unlisted_prob, &unlisted_ns);
    let mut lifecycles = empty_group(LIFECYCLES, LIFECYCLE_SCHEMA, &unlisted_prob, &unlisted_ns);
    let mut rules = empty_group(DIR, "rule", &unlisted_prob, &unlisted_ns);
    for path in &found.toml_files {
        let mut sink = Sink::new(path, "");
        sink.error(
            "vocab.toml",
            None,
            format!("TOML vocabulary file `{path}` is no longer read directly"),
        )
        .help(
            "run `writfold kb vocab fmt` (or `writfold kb migrate`) to convert to `.vocab` files"
                .into(),
        );
        let prob = Problem {
            path: path.clone(),
            report: sink.report(),
        };
        push_failed_all(
            path,
            "",
            "unreadable",
            "",
            &prob,
            (&mut kinds, &mut relations, &mut lifecycles, &mut rules),
        );
    }
    for (ns, name) in found.vocab_files {
        let shown = if ns.is_empty() {
            format!("{DIR}/{name}")
        } else {
            format!("{DIR}/{ns}/{name}")
        };
        load_one_file(
            root,
            &ns,
            &shown,
            (&mut kinds, &mut relations, &mut lifecycles, &mut rules),
        );
    }
    Some(Vocabulary {
        kinds,
        relations,
        lifecycles,
        rules,
        up: std::cell::OnceCell::new(),
        graph: std::cell::OnceCell::new(),
    })
}

fn empty_group<T>(
    dir: &'static str,
    schema: &'static str,
    unlisted: &Option<Problem>,
    unlisted_namespaces: &[String],
) -> Group<T> {
    Group {
        dir,
        schema,
        unlisted: unlisted.clone(),
        unlisted_namespaces: unlisted_namespaces.to_vec(),
        files: Vec::new(),
    }
}

fn load_one_file(
    root: &Path,
    ns: &str,
    shown: &str,
    groups: (
        &mut Group<super::Kind>,
        &mut Group<super::Relation>,
        &mut Group<super::Lifecycle>,
        &mut Group<super::RuleDecl>,
    ),
) {
    let bytes = match crate::files::bytes(root.join(shown)) {
        Ok(b) => b,
        Err(e) => {
            let prob = Problem::whole(
                shown,
                shown,
                "file.unreadable",
                format!("cannot be read: {e}"),
            );
            push_failed_all(shown, ns, "unreadable", "", &prob, groups);
            return;
        }
    };
    let digest = crate::hex::hex(&Sha256::digest(&bytes));
    let Ok(text) = std::str::from_utf8(&bytes) else {
        let prob = Problem::whole(shown, shown, "file.unreadable", "is not UTF-8 text".into());
        push_failed_all(shown, ns, &digest, "", &prob, groups);
        return;
    };
    let module = match writfold_records::vocab::read(text) {
        Ok(m) => m,
        Err(d) => {
            let prob = Problem {
                path: shown.to_owned(),
                report: diag_report(shown, text, d),
            };
            push_failed_all(shown, ns, &digest, text, &prob, groups);
            return;
        }
    };
    let mut k_out = Vec::new();
    let mut r_out = Vec::new();
    let mut l_out = Vec::new();
    let mut u_out = Vec::new();
    for decl in &module.decls {
        let res = match decl {
            Decl::Kind(k) => lower_kind(k, shown, text).map(|v| {
                let stem = v.name.clone();
                k_out.push(parsed_ok(&stem, ns, shown, &digest, text, v));
            }),
            Decl::ExtendKind(e) => lower_extend_kind(e, shown, text).map(|v| {
                let stem = v.name.clone();
                k_out.push(parsed_ok(&stem, ns, shown, &digest, text, v));
            }),
            Decl::Relation(r) => lower_relation(r, shown, text).map(|v| {
                let stem = v.name.clone();
                r_out.push(parsed_ok(&stem, ns, shown, &digest, text, v));
            }),
            Decl::Lifecycle(l) => lower_lifecycle(l, shown, text).map(|v| {
                let stem = v.name.clone();
                l_out.push(parsed_ok(&stem, ns, shown, &digest, text, v));
            }),
            Decl::Rule(r) => {
                let v = lower_rule(r, shown, text);
                let stem = v.name.clone();
                u_out.push(parsed_ok(&stem, ns, shown, &digest, text, v));
                Ok(())
            }
        };
        if let Err(report) = res {
            let prob = Problem {
                path: shown.to_owned(),
                report,
            };
            push_failed_all(shown, ns, &digest, text, &prob, groups);
            return;
        }
    }
    groups.0.files.extend(k_out);
    groups.1.files.extend(r_out);
    groups.2.files.extend(l_out);
    groups.3.files.extend(u_out);
}

/// Check a single `.vocab` file's syntax and lowering, returning its diagnostic report.
pub fn check_text(shown: &str, text: &str) -> writfold_sources::diag::Report {
    let module = match writfold_records::vocab::read(text) {
        Ok(m) => m,
        Err(d) => return diag_report(shown, text, d),
    };
    let mut report = writfold_sources::diag::Report::default();
    for decl in &module.decls {
        let res = match decl {
            Decl::Kind(k) => lower_kind(k, shown, text).map(|_| ()),
            Decl::ExtendKind(e) => lower_extend_kind(e, shown, text).map(|_| ()),
            Decl::Relation(r) => lower_relation(r, shown, text).map(|_| ()),
            Decl::Lifecycle(l) => lower_lifecycle(l, shown, text).map(|_| ()),
            Decl::Rule(_) => Ok(()),
        };
        if let Err(r) = res {
            report.extend(r);
        }
    }
    report
}

fn parsed_ok<T>(stem: &str, ns: &str, shown: &str, digest: &str, text: &str, val: T) -> Parsed<T> {
    Parsed {
        stem: stem.to_owned(),
        ns: ns.to_owned(),
        shown: shown.to_owned(),
        digest: digest.to_owned(),
        text: text.to_owned(),
        value: Ok(val),
    }
}

fn failed_entry<T>(
    stem: &str,
    ns: &str,
    shown: &str,
    digest: &str,
    text: &str,
    prob: &Problem,
) -> Parsed<T> {
    Parsed {
        stem: stem.to_owned(),
        ns: ns.to_owned(),
        shown: shown.to_owned(),
        digest: digest.to_owned(),
        text: text.to_owned(),
        value: Err(prob.clone()),
    }
}

fn push_failed_all(
    shown: &str,
    ns: &str,
    digest: &str,
    text: &str,
    prob: &Problem,
    groups: (
        &mut Group<super::Kind>,
        &mut Group<super::Relation>,
        &mut Group<super::Lifecycle>,
        &mut Group<super::RuleDecl>,
    ),
) {
    let stem = shown
        .rsplit('/')
        .next()
        .unwrap_or(shown)
        .trim_end_matches(".vocab")
        .trim_end_matches(".toml");
    for u in [
        &mut groups.0.unlisted_namespaces,
        &mut groups.1.unlisted_namespaces,
        &mut groups.2.unlisted_namespaces,
        &mut groups.3.unlisted_namespaces,
    ] {
        if !u.iter().any(|existing| existing == ns) {
            u.push(ns.to_owned());
        }
    }
    groups
        .0
        .files
        .push(failed_entry(stem, ns, shown, digest, text, prob));
    groups
        .1
        .files
        .push(failed_entry(stem, ns, shown, digest, text, prob));
    groups
        .2
        .files
        .push(failed_entry(stem, ns, shown, digest, text, prob));
    groups
        .3
        .files
        .push(failed_entry(stem, ns, shown, digest, text, prob));
}
