//! Guidelines with `applies_to` file patterns (#1885):
//!
//! A skill under `.writfold/skills/<id>.toml` may declare
//! `applies_to = ["src/api/**", "!src/api/gen/**"]`. Any guarded write to a
//! file `P` requires EVERY live guideline whose `applies_to` matches `P` to
//! be loaded in the session ledger since the last cut at its PRESENT
//! instruction digest.
//!
//! Decision logic is routed through the proved
//! [`writfold_core::followed::guideline_met`] and
//! [`writfold_core::followed::all_guidelines_met`] kernels.
use super::event::Kind;
use super::ledger;
use super::skill_decl::{Decl, declared};
use crate::agents::DefKind;
use crate::agents::inspect::table_at;
use crate::workspace::Workspace;
use std::path::Path;
use writfold_core::followed::{GuidelineStatus, all_guidelines_met, guideline_met};
use writfold_core::scope;

/// One declared guideline that carries `applies_to` patterns.
#[derive(Clone, Debug)]
pub struct Guideline {
    pub id: String,
    pub applies_to: Vec<String>,
    pub digest: Option<String>,
    pub file: Option<(String, String)>,
}

/// Evaluation of all `applies_to` guidelines against one written file.
#[derive(Clone, Debug)]
pub struct CheckResult {
    pub admitted: bool,
    pub matched: Vec<String>,
    pub missing: Vec<(String, String)>,
}

/// Load every declared skill carrying non-empty `applies_to` patterns in the
/// KB root and enclosing repository.
pub fn declared_guidelines(kb: &Path, cwd: &Path) -> Vec<Guideline> {
    let top = crate::defs::files::enclosing(kb, cwd);
    let table = table_at(kb, top.as_deref());
    let mut out = Vec::new();
    for def in &table.defs {
        if def.kind != DefKind::Skill || def.applies_to.is_empty() {
            continue;
        }
        let (digest, file) = match declared(kb, cwd, &def.id) {
            Decl::Declared { digest, file } => (Some(digest), file),
            Decl::Undeclared | Decl::Unreadable(_) => (None, None),
        };
        out.push(Guideline {
            id: def.id.clone(),
            applies_to: def.applies_to.clone(),
            digest,
            file,
        });
    }
    out
}

/// Whether `patterns` (`applies_to` globs, supporting `!` exclusions) match
/// `rel_path`.
pub fn matches_path(patterns: &[String], rel_path: &str) -> bool {
    let refs: Vec<&str> = patterns.iter().map(String::as_str).collect();
    scope::in_scope(&refs, rel_path)
}

fn after_last_cut(lines: &[ledger::Line]) -> &[ledger::Line] {
    match lines.iter().rposition(|l| l.cut) {
        Some(idx) => &lines[idx + 1..],
        None => lines,
    }
}

fn ledger_status(lines: &[ledger::Line], actor: &str, guideline: &Guideline) -> (bool, bool) {
    let window = after_last_cut(lines);
    let loads: Vec<&ledger::Line> = window
        .iter()
        .filter(|l| {
            !l.cut
                && !l.tree
                && (l.actor == actor || actor.is_empty())
                && ((l.kind == Some(Kind::Skill) && l.subject == guideline.id)
                    || (l.kind == Some(Kind::FileRead)
                        && guideline.file.as_ref().is_some_and(|(in_repo, _)| {
                            l.path.as_deref() == Some(in_repo.as_str())
                        })))
        })
        .collect();
    let live = !loads.is_empty();
    let digest_matches = guideline
        .digest
        .as_deref()
        .is_some_and(|now| loads.iter().any(|l| l.digest.as_deref() == Some(now)));
    (live, digest_matches)
}

/// Judge a guarded write to `rel_path` against every live guideline with
/// `applies_to`, calling the proved [`all_guidelines_met`] and
/// [`guideline_met`] kernels.
pub fn check_file(
    ws: &Workspace,
    cwd: &Path,
    session: Option<&str>,
    actor: &str,
    rel_path: &str,
) -> CheckResult {
    let guidelines = declared_guidelines(&ws.root, cwd);
    if guidelines.is_empty() {
        return CheckResult {
            admitted: true,
            matched: Vec::new(),
            missing: Vec::new(),
        };
    }
    let lines = session
        .and_then(|s| ledger::path(ws, s))
        .map(|p| ledger::read(&p).lines)
        .unwrap_or_default();
    check_file_with(&guidelines, &lines, actor, rel_path)
}

/// Pure helper evaluating `guidelines` against parsed ledger lines.
pub fn check_file_with(
    guidelines: &[Guideline],
    lines: &[ledger::Line],
    actor: &str,
    rel_path: &str,
) -> CheckResult {
    let mut statuses = Vec::with_capacity(guidelines.len());
    let mut matched = Vec::new();
    let mut missing = Vec::new();
    for g in guidelines {
        let matches = matches_path(&g.applies_to, rel_path);
        let (live, digest_matches) = ledger_status(lines, actor, g);
        let st = GuidelineStatus {
            matches_file: matches,
            live,
            digest_matches,
        };
        statuses.push(st);
        if matches {
            matched.push(g.id.clone());
            if !guideline_met(st) {
                let why = match (live, digest_matches, &g.digest) {
                    (false, _, Some(d)) => format!(
                        "guideline {} (at {d}) applies to {rel_path} and has not been loaded",
                        g.id
                    ),
                    (true, false, Some(d)) => format!(
                        "guideline {} changed (now {d}) and is owed again for {rel_path}",
                        g.id
                    ),
                    _ => format!("guideline {} could not be read for {rel_path}", g.id),
                };
                missing.push((g.id.clone(), why));
            }
        }
    }
    let admitted = all_guidelines_met(&statuses);
    CheckResult {
        admitted,
        matched,
        missing,
    }
}

/// Check whether `rel_path` is covered by at least one `applies_to` guideline
/// or listed in `no_guideline_for`.
pub fn uncovered_files(
    files: &[String],
    guidelines: &[Guideline],
    no_guideline_for: &[String],
) -> Vec<String> {
    if guidelines.is_empty() {
        return Vec::new();
    }
    let exempt: Vec<&str> = no_guideline_for.iter().map(String::as_str).collect();
    files
        .iter()
        .filter(|path| {
            !scope::in_scope(&exempt, path)
                && !guidelines.iter().any(|g| matches_path(&g.applies_to, path))
        })
        .cloned()
        .collect()
}

/// Find every file under `repo` covered by no declared `applies_to`
/// guideline and not listed in any flow's `no_guideline_for` (#1885).
pub fn uncovered_in_repo(kb: &Path, repo: &Path) -> Vec<String> {
    let guidelines = declared_guidelines(kb, repo);
    if guidelines.is_empty() {
        return Vec::new();
    }
    let mut exempt = Vec::new();
    let (flows, _) = super::flow::load(&kb.join(super::flow::DIR), super::flow::DIR);
    for f in flows {
        exempt.extend(f.no_guideline_for);
    }
    let (repo_flows, _) = super::flow::load(&repo.join(super::flow::DIR), super::flow::DIR);
    for f in repo_flows {
        exempt.extend(f.no_guideline_for);
    }
    let files = repo_files(repo);
    uncovered_files(&files, &guidelines, &exempt)
}

fn repo_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    collect_files(root, root, &mut out);
    out.sort();
    out
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || name_str == "target" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out);
        } else if path.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(rel.to_string_lossy().into_owned());
        }
    }
}
