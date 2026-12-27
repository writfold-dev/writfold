//! `writfold kb lint [PATH…] [--repo DIR] [--deny-warnings] [--json]`:
//! every definition file a person writes, in the KB root's `.writfold/`
//! and the repository's, checked with every fault reported, then the
//! references between them ([`super::lint_refs`]). It reads files only:
//! no command, no checker, no Git, no index, nothing written. Exit 0
//! without errors; 2 with an error (or a warning under
//! `--deny-warnings`); 1 for a usage or IO error; never 3.
use super::Problem;
use super::graph::{Graph, Handoff};
use super::text_lint;
use crate::emit::Output;
use crate::error::{KbError, Result};
use crate::gate::def::Origin;
use std::path::{Path, PathBuf};
use writfold_core::diag::Report;

/// What a file is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Gate,
    Guard,
    Flow,
    /// An instructions file that repeats the flow text (#721).
    FlowText,
    Template,
    Required,
    Mode,
    Deny,
    Delivery,
    Source,
    Store,
    Repo,
    Queries,
    Record,
    Catalog,
    Harness,
    Site,
    Tool,
    Skill,
    Agent,
    RunPolicy,
    VocabKind,
    VocabRelation,
    VocabLifecycle,
    Links,
}

/// One file read: where it is, how it is shown, its text and its faults.
pub struct File {
    pub kind: Kind,
    pub origin: Origin,
    /// The directory holding it.
    pub dir: PathBuf,
    pub stem: String,
    /// As rows show it: `.writfold/gates/unit.toml`, `<repo>:.writfold/…`.
    pub shown: String,
    pub text: String,
    pub report: Report,
}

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
        Kind::Queries => super::queries::lint(text, shown),
        Kind::Record => None,
        Kind::Links => crate::history::links::check(text, shown).err(),
        Kind::Catalog => crate::catalog::decl::check(text, stem, shown).err(),
        Kind::Harness => crate::guard::binding::check(text, stem, shown).err(),
        Kind::VocabKind => crate::vocab::decl::kind(text, stem, shown).err(),
        Kind::VocabRelation => crate::vocab::decl::relation(text, stem, shown).err(),
        Kind::VocabLifecycle => crate::vocab::decl_life::lifecycle(text, stem, shown).err(),
        Kind::Site => crate::guard::posture::check(text, shown).err(),
        Kind::RunPolicy => {
            Some(super::lint_runs::report(text)).filter(|r| !r.diagnostics.is_empty())
        }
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
        report.sources.push(writfold_core::diag::Source {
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
        let found = crate::vocab::walk::walk(top, rel, crate::gate::def::list);
        let names = found.files.into_iter().map(|e| (e.ns, e.name)).collect();
        return (names, found.unlisted);
    }
    let dir = top.join(rel);
    let (_, names, why) = crate::gate::def::classify(&dir, crate::gate::def::list);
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
            let report = crate::gate::def::unlisted(&at, &shown, &why).report;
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
            let (text, report) = match super::read_text(&dir.join(&name), &shown) {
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
    let shown = super::queries::DEFAULT;
    let path = kb.join(shown);
    if !path.is_file() {
        return None;
    }
    let (text, report) = match super::read_text(&path, shown) {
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

/// The top of the Git repository holding `cwd` (the nearest directory
/// with a `.git` entry), when it is not the KB root's.
pub fn enclosing(kb: &Path, cwd: &Path) -> Option<PathBuf> {
    let kb = std::fs::canonicalize(kb).ok();
    let top = cwd.ancestors().find(|d| d.join(".git").exists())?;
    (std::fs::canonicalize(top).ok() != kb).then(|| top.to_path_buf())
}

/// `kb lint` from its request ([`crate::Verb::Lint`]).
pub fn run(kb: &Path, request: &crate::Request, standing: Vec<String>) -> Result<Output> {
    let crate::Verb::Lint {
        paths,
        repo,
        deny_warnings,
        records,
    } = &request.verb
    else {
        return Err(KbError::Usage("not a lint request".into()));
    };
    let given = (paths.as_slice(), repo.as_deref(), *deny_warnings, *records);
    execute(kb, request, (given, standing))
}

/// The paths, the repository, `--deny-warnings` and `--records`.
pub type Given<'a> = (&'a [PathBuf], Option<&'a Path>, bool, bool);

/// Run the lint over the KB root and the repository in view.
pub fn execute(
    kb: &Path,
    request: &crate::Request,
    (given, standing): (Given<'_>, Vec<String>),
) -> Result<Output> {
    let (paths, repo, deny, records) = given;
    let repo = match records {
        true => None,
        false => repository(kb, &request.cwd, repo)?,
    };
    let mut all = match records {
        true => super::records::files(kb),
        false => files(kb, Origin::Kb, ""),
    };
    if !records {
        all.extend(queries(kb));
        all.extend(super::lint_site::file(kb));
        all.extend(super::lint_runs::file(kb));
        all.extend(super::lint_links::file(kb));
        all.extend(super::lint_flow::texts(kb, &request.cwd, repo.as_deref()));
    }
    if let Some(top) = &repo {
        let name = top
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        all.extend(files(top, Origin::Repo, &format!("{name}:")));
    }
    let mut note = None;
    let (mut report, texts) = match records {
        true => (Report::default(), text_lint::Found::none()),
        false => {
            let graph = Graph::build(&all, &Handoff::Absent);
            let found = text_lint::check(&all, &graph, repo.is_some());
            let mut report = super::lint_refs::check_with(&all, repo.is_some(), &graph);
            let un = super::lint_unreferenced::check(&all, &graph);
            report.extend(un.report);
            note = un.note;
            (report, found)
        }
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
        report.extend(super::lint_looks::check(kb));
        report.extend(super::lint_covers::check(kb));
    }
    let label = if records { "record" } else { "definition" };
    Ok(super::lint_out::output(
        &all,
        report,
        request.json,
        (
            deny,
            label,
            super::lint_out::Read {
                texts: texts.texts,
                refs: texts.refs,
                note,
                standing,
            },
        ),
    ))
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
