//! `writfold kb lint [PATH…] [--repo DIR] [--deny-warnings] [--json]`:
//! every definition file a person writes, in the KB root's `.writfold/`
//! and the repository's, checked with every fault reported, then the
//! references between them ([`super::lint_refs`]). It reads files only:
//! no command, no checker, no Git, no index, nothing written. Exit 0
//! without errors; 2 with an error (or a warning under
//! `--deny-warnings`); 1 for a usage or IO error; never 3.
pub mod agents_from;
pub mod covers;
pub mod cycles;
pub mod flow;
pub mod graph;
mod graph_edges;
mod graph_flow;
pub mod graph_kb;
mod graph_plan;
pub mod graph_reach;
mod graph_route;
mod guardrails;
pub mod items_from;
pub mod links;
pub mod looks;
pub mod out;
pub mod policy;
pub mod refs;
pub mod runs;
pub mod site;
pub mod text_lint;
pub mod unreferenced;
pub mod vocab;
pub mod wired;
mod wired_records;

pub use crate::defs::files::{File, Kind, enclosing};
use crate::defs::{Origin, Problem};
use crate::emit::Output;
use crate::error::{KbError, Result};
use graph::Handoff;
use std::path::{Path, PathBuf};
use writfold_sources::diag::Report;

/// Pairs of words: a namespace and a file name, or a path and why.
type Pairs = Vec<(String, String)>;

const DIRS: [(&str, Kind); 16] = [
    (crate::gate::def::DIR, Kind::Gate),
    (crate::guard::rules::DIR, Kind::Guard),
    (crate::guard::flow::DIR, Kind::Flow),
    (crate::plan::template::DIR, Kind::Template),
    (crate::deliver::config::DIR, Kind::Mode),
    (crate::stale::kinds::DIR, Kind::Source),
    (crate::store::DIR, Kind::Store),
    (crate::declared::DIR, Kind::Repo),
    (crate::catalog::DIR, Kind::Catalog),
    (crate::guard::binding::DIR, Kind::Harness),
    (crate::agents::TOOLS, Kind::Tool),
    (crate::agents::SKILLS, Kind::Skill),
    (crate::agents::AGENTS, Kind::Agent),
    (crate::vocab::KINDS, Kind::VocabKind),
    (crate::vocab::RELATIONS, Kind::VocabRelation),
    (crate::vocab::LIFECYCLES, Kind::VocabLifecycle),
];

fn check(kind: Kind, origin: Origin, dir: &Path, stem: &str, shown: &str, text: &str) -> Report {
    let failed = match kind {
        Kind::Gate => crate::gate::def_check::check(text, stem, origin, dir, shown).err(),
        Kind::Guard => match crate::guard::rules::parse(text, stem, shown) {
            Ok(rule) => crate::guard::rule_kinds::hint(text, shown, &rule),
            Err(report) => Some(report),
        },
        Kind::FlowText => None,
        Kind::Flow => crate::guard::flow::read(text, stem, shown).err(),
        Kind::Template => crate::plan::template::check(text, Some(stem), shown).err(),
        Kind::Required => match crate::plan::required::parse_shown(text.as_bytes(), shown) {
            Err(KbError::Definition(report)) => Some(*report),
            _ => None,
        },
        Kind::Source => crate::stale::kind_check::check(text, stem, shown).err(),
        Kind::Store => crate::store::check::check(text, stem, shown).err(),
        Kind::Repo => crate::declared::check::check(text, stem, shown).err(),
        Kind::Queries => crate::defs::queries::lint(text, shown),
        Kind::Record => None,
        Kind::Links => crate::history::links::check(text, shown).err(),
        Kind::Catalog => crate::catalog::decl::check(text, stem, shown).err(),
        Kind::Harness => crate::guard::binding::check(text, stem, shown).err(),
        Kind::VocabKind => crate::vocab::decl::kind(text, stem, shown).err(),
        Kind::VocabRelation => crate::vocab::decl::relation(text, stem, shown).err(),
        Kind::VocabLifecycle => crate::vocab::decl_life::lifecycle(text, stem, shown).err(),
        Kind::Site => crate::guard::posture::check(text, shown).err(),
        Kind::RunPolicy => Some(runs::report(text)).filter(|r| !r.diagnostics.is_empty()),
        Kind::Tool | Kind::Skill | Kind::Agent => {
            let top = crate::agents::inspect::top_of(dir);
            (crate::agents::refs::def_kind(kind))
                .and_then(|k| crate::agents::manifest::check(k, text, stem, shown, &top).err())
        }
        Kind::Mode | Kind::Deny | Kind::Delivery => {
            crate::deliver::config::check_file(dir, stem, shown, text).err()
        }
    };
    let mut report = failed.unwrap_or_default();
    if report.sources.is_empty() {
        report.sources.push(writfold_sources::diag::Source {
            file: shown.to_owned(),
            text: text.to_owned(),
        });
    }
    report
}

/// The file names under `rel` (each with its namespace), and each
/// directory that could not be listed in full with why. A vocabulary's
/// subdirectories are namespaces (#298).
fn listing(top: &Path, rel: &str, kind: Kind) -> (Pairs, Pairs) {
    let vocab = matches!(
        kind,
        Kind::VocabKind | Kind::VocabRelation | Kind::VocabLifecycle
    );
    if vocab {
        let found = crate::vocab::walk::walk(top, rel, crate::defs::discover::list);
        let names = found.files.into_iter().map(|e| (e.ns, e.name)).collect();
        return (names, found.unlisted);
    }
    let dir = top.join(rel);
    let (_, names, why) = crate::defs::discover::classify(&dir, crate::defs::discover::list);
    let names = names.into_iter().map(|n| (String::new(), n)).collect();
    let whys = why.map(|w| (rel.to_owned(), w)).into_iter().collect();
    (names, whys)
}

/// Every definition file under `top`'s `.writfold/`, read and checked.
pub fn files(top: &Path, origin: Origin, prefix: &str) -> Vec<File> {
    let mut out = Vec::new();
    for (rel, kind) in DIRS {
        // A vocabulary is the KB root's: a code repository's is not read.
        if origin == Origin::Repo
            && matches!(
                kind,
                Kind::VocabKind | Kind::VocabRelation | Kind::VocabLifecycle
            )
        {
            continue;
        }
        let (names, whys) = listing(top, rel, kind);
        for (at, why) in whys {
            let dir = top.join(&at);
            // A directory that cannot be listed is a fault at its path (#56).
            let shown = format!("{prefix}{at}");
            let report = crate::defs::discover::unlisted(&at, &shown, &why).report;
            out.push(File {
                kind,
                origin,
                dir: dir.clone(),
                stem: String::new(),
                shown,
                text: String::new(),
                report,
            });
        }
        let mut names: Vec<(String, String)> = (names.into_iter())
            .filter(|(_, n)| n.ends_with(".toml") && !n.starts_with('.'))
            .collect();
        names.sort();
        for (ns, name) in names {
            let dir = match ns.is_empty() {
                true => top.join(rel),
                false => top.join(rel).join(&ns),
            };
            let stem = name.trim_end_matches(".toml").to_owned();
            let kind = match (kind, stem.as_str()) {
                (Kind::Template, crate::plan::template::RESERVED) => Kind::Required,
                (Kind::Mode, "guard") => Kind::Delivery,
                (Kind::Mode, s) if s.starts_with("deny-") => Kind::Deny,
                (Kind::Source | Kind::Store | Kind::Mode | Kind::Catalog, _)
                    if origin == Origin::Repo =>
                {
                    continue;
                }
                _ => kind,
            };
            let place = match ns.is_empty() {
                true => String::new(),
                false => format!("{ns}/"),
            };
            let shown = format!("{prefix}{rel}/{place}{name}");
            let (text, report) = match crate::defs::read_text(&dir.join(&name), &shown) {
                Ok(text) => {
                    let report = check(kind, origin, &dir, &stem, &shown, &text);
                    (text, report)
                }
                Err(Problem { report, .. }) => (String::new(), report),
            };
            out.push(File {
                kind,
                origin,
                dir: dir.clone(),
                stem: crate::vocab::names::qualify(&ns, &stem),
                shown,
                text,
                report,
            });
        }
    }
    out
}

/// `.writfold/queries.jsonl` of the KB root, when it exists.
pub(super) fn queries(kb: &Path) -> Option<File> {
    let shown = crate::defs::queries::DEFAULT;
    let path = kb.join(shown);
    if !path.is_file() {
        return None;
    }
    let (text, report) = match crate::defs::read_text(&path, shown) {
        Ok(text) => {
            let dir = path.parent().unwrap_or(kb);
            let report = check(Kind::Queries, Origin::Kb, dir, "queries", shown, &text);
            (text, report)
        }
        Err(Problem { report, .. }) => (String::new(), report),
    };
    let dir = kb.join(".writfold");
    Some(File {
        kind: Kind::Queries,
        origin: Origin::Kb,
        dir,
        stem: "queries".into(),
        shown: shown.into(),
        text,
        report,
    })
}

/// The repository in view: `--repo`, else the repository holding `cwd`
/// (found by `stat`, never by Git) when it is not the KB root.
fn repository(kb: &Path, cwd: &Path, repo: Option<&Path>) -> Result<Option<PathBuf>> {
    if let Some(repo) = repo {
        let repo = cwd.join(repo);
        return match repo.is_dir() {
            true => Ok(Some(repo)),
            false => Err(KbError::Usage(format!(
                "--repo {}: not a directory",
                repo.display()
            ))),
        };
    }
    Ok(enclosing(kb, cwd))
}

/// The paths, the repository, `--deny-warnings` and `--records`.
pub type Given<'a> = (&'a [PathBuf], Option<&'a Path>, bool, bool);

/// Run the lint over the KB root and the repository in view.
pub fn execute(
    kb: &Path,
    request: &crate::place::Place,
    (given, standing): (Given<'_>, Vec<String>),
) -> Result<Output> {
    let (paths, repo, deny, records) = given;
    let repo = match records {
        true => None,
        false => repository(kb, &request.cwd, repo)?,
    };
    let mut all = match records {
        true => {
            let mut found = crate::defs::records::files(kb);
            check_plan_parts(kb, &mut found);
            runs::check_run_paths(kb, &mut found);
            found
        }
        false => files(kb, Origin::Kb, ""),
    };
    if !records {
        all.extend(queries(kb));
        all.extend(site::file(kb));
        all.extend(runs::file(kb));
        all.extend(links::file(kb));
        all.extend(vocab::vocab_files(kb, ""));
        all.extend(flow::texts(kb, &request.cwd, repo.as_deref()));
    }
    if let Some(top) = &repo {
        let name = top
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        all.extend(files(top, Origin::Repo, &format!("{name}:")));
    }
    let mut note = None;
    let (mut report, texts) = if records {
        (Report::default(), text_lint::Found::none())
    } else {
        let g = graph::build(&all, &Handoff::Absent);
        let found = text_lint::check(&all, &g, repo.is_some());
        let mut report = refs::check_with(&all, repo.is_some(), &g);
        let un = unreferenced::check(&all, &g);
        report.extend(un.report);
        note = un.note;
        (report, found)
    };
    let wanted = wanted(kb, repo.as_deref(), &request.cwd, paths, &all)?;
    let all: Vec<File> = all
        .into_iter()
        .filter(|f| wanted.contains(&f.shown))
        .collect();
    report.diagnostics.retain(|d| wanted.contains(&d.file));
    for (owner, found) in texts.reports {
        if wanted.contains(&owner) {
            report.extend(found);
        }
    }
    for f in &all {
        report.extend(f.report.clone());
    }
    let order: Vec<&str> = all.iter().map(|f| f.shown.as_str()).collect();
    report
        .sources
        .sort_by_key(|s| order.iter().position(|o| *o == s.file));
    report.sort();
    if !records && paths.is_empty() {
        extend_kb_checks(kb, &mut report);
        report.extend(flow::deadlock_and_cycles(kb, repo.as_deref()));
        if let Some(top) = &repo {
            report.extend(flow::guideline_coverage(kb, top));
        }
    }
    let label = if records { "record" } else { "definition" };
    let read = out::Read {
        texts: texts.texts,
        refs: texts.refs,
        note,
        standing,
    };
    Ok(out::output(&all, report, request.json, (deny, label, read)))
}

/// The shown names of the files `paths` select (every file without).
fn wanted(
    kb: &Path,
    repo: Option<&Path>,
    cwd: &Path,
    paths: &[PathBuf],
    all: &[File],
) -> Result<Vec<String>> {
    if paths.is_empty() {
        return Ok(all.iter().map(|f| f.shown.clone()).collect());
    }
    let mut out = Vec::new();
    for path in paths {
        let real = std::fs::canonicalize(cwd.join(path))
            .map_err(|e| KbError::Usage(format!("{}: {e}", path.display())))?;
        let found = all.iter().find(|f| {
            let top = match f.origin {
                Origin::Kb => Some(kb),
                Origin::Repo => repo,
            };
            let rel = f.shown.split_once(':').map_or(f.shown.as_str(), |(_, r)| r);
            top.and_then(|t| std::fs::canonicalize(t.join(rel)).ok()) == Some(real.clone())
        });
        match found {
            Some(f) => out.push(f.shown.clone()),
            None => {
                return Err(KbError::Usage(format!(
                    "{}: not a definition file kb lint reads",
                    path.display()
                )));
            }
        }
    }
    Ok(out)
}

fn extend_kb_checks(kb: &Path, report: &mut Report) {
    report.extend(looks::check(kb));
    report.extend(covers::check(kb));
    report.extend(crate::proposal::lint::check(kb));
    report.extend(vocab::check_kb(kb));
}

/// Report any run whose policy pins name missing splice files (`plan-part`, #1812).
fn check_plan_parts(kb: &Path, all: &mut [File]) {
    for file in all.iter_mut() {
        let Some(rp) = crate::layout::split_run_path(&file.shown) else {
            continue;
        };
        if rp.rest != "manifest.json" {
            continue;
        }
        let (pins, _) = crate::plan::pin::read(kb, rp.dir, rp.id);
        let part = crate::plan::pin::part(kb, rp.dir, &pins);
        if part.is_part() {
            let mut sink = crate::defs::Sink::new(&file.shown, &file.text);
            sink.error("plan.part", None, part.refusal(rp.id))
                .help(part.next_command(rp.id));
            file.report.extend(sink.report());
        }
    }
}
