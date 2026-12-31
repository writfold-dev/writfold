//! First-start offer to give an unhomed repository a home in the KB (#1063,
//! with the 26 December 2026 amendment after #1582).
//!
//! Rules:
//! - The project is **never** taken from a run that came through the shared pointer.
//! - An offer is proposed only when no asset's locator names this repository
//!   AND either:
//!   1. a run that **this work tree or this session** made current names
//!      exactly one KB project, OR
//!   2. the KB holds **exactly one** project.
//! - The exact JSON bytes shown in the box come directly from
//!   `writfold_kb::write::asset::plan`, and Yes runs the `record asset` verb.
//! - No is kept per `(kb, repo)` in the operator's state so it is not asked again.
use std::path::{Path, PathBuf};
use writfold_kb::{
    index::query,
    session::Session,
    verbs::home::{Inferred, infer_in},
    workspace::{Workspace, find_repo, seat},
    write::{
        Op,
        asset::{Asset, plan as plan_asset},
    },
};

const DECLINED_FILE: &str = "declined-kb-homes";

/// A proposed KB asset record for the current repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Candidate {
    pub project: String,
    pub asset_id: String,
    pub kind: String,
    pub name: String,
    pub locator: String,
    pub path: String,
    pub record_json: String,
    pub command: String,
    pub kb: PathBuf,
    pub repo_root: PathBuf,
    /// True if the operator previously answered No for this `(kb, repo)`.
    pub declined: bool,
}

/// Inspect `(kb, cwd)` to see whether to offer recording this repository as a KB asset.
/// Returns `None` when the repository already has a home, has no remote, is the KB itself,
/// or no unambiguous candidate project exists under the 26 Dec amendment.
pub fn find(kb: &Path, cwd: &Path, operator_dir: Option<&Path>) -> Option<Candidate> {
    let ws = writfold_kb::workspace::discover(Some(kb), cwd).ok()?;
    let repo = find_repo(cwd).ok().flatten()?;
    if is_kb_repo(&ws, &repo.git_dir) {
        return None;
    }
    let tool = match &ws.repo {
        Some(_) => Some(writfold_kb::workspace::GitTool::locate().ok()?),
        None => None,
    };
    let now = writfold_kb::time::now();
    let session = Session::open(&ws, tool.as_ref(), false, now).ok()?;
    let locator = match infer_in(&ws, &session.conn, true, cwd).ok()? {
        Inferred::Nothing(Some(url)) => url,
        _ => return None,
    };
    let project = candidate_project(&ws, &session)?;
    let name = repo
        .work_tree
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("repository")
        .to_owned();
    let asset_id = fresh_slug(&session, &slugify(&name))?;
    let kind = "repository".to_owned();
    let asset = Asset {
        id: asset_id.clone(),
        kind: kind.clone(),
        name: name.clone(),
        locator: Some(locator.clone()),
        projects: vec![project.clone()],
        ..Asset::default()
    };
    let planned = plan_asset(&session, &asset).ok()?;
    let (path, record_json) = planned.ops.into_iter().find_map(|op| match op {
        Op::Create { path, bytes } => Some((path, String::from_utf8(bytes).ok()?)),
        _ => None,
    })?;
    let command = format!(
        "writfold kb record asset {asset_id} --kind {kind} --name {} --locator {locator} --projects {project}",
        shell_word(&name)
    );
    let declined = operator_dir.is_some_and(|dir| is_declined(dir, &ws.root, &repo.work_tree));
    Some(Candidate {
        project,
        asset_id,
        kind,
        name,
        locator,
        path,
        record_json,
        command,
        kb: ws.root,
        repo_root: repo.work_tree,
        declined,
    })
}

/// Write the candidate asset through `writfold kb record asset`.
pub fn record(candidate: &Candidate) -> Result<String, String> {
    let args = [
        "record",
        "asset",
        &candidate.asset_id,
        "--kind",
        &candidate.kind,
        "--name",
        &candidate.name,
        "--locator",
        &candidate.locator,
        "--projects",
        &candidate.project,
        "--kb",
        &candidate.kb.display().to_string(),
    ]
    .map(str::to_owned);
    let out = writfold_app::kb::main(&args, candidate.repo_root.clone());
    if out.code != 0 {
        return Err(format!(
            "could not record asset {}: {}{}",
            candidate.asset_id,
            out.stderr.trim(),
            out.stdout.trim()
        ));
    }
    Ok(format!(
        "recorded {} for project {} (uncommitted until you commit it in the KB)",
        candidate.path, candidate.project
    ))
}

/// Remember that the operator said No for this `(kb, repo)` pair.
pub fn decline(operator_dir: Option<&Path>, kb: &Path, repo_root: &Path) -> Result<(), String> {
    let Some(dir) = operator_dir else {
        return Ok(());
    };
    let key = pair_key(kb, repo_root);
    let file = dir.join(DECLINED_FILE);
    let mut lines: Vec<String> = std::fs::read_to_string(&file)
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if !lines.iter().any(|l| l == &key) {
        lines.push(key);
    }
    let body = format!("{}\n", lines.join("\n"));
    write_private(dir, &file, body.as_bytes())
}

fn write_private(dir: &Path, file: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    writfold_runtime::fs::replace(file, bytes, writfold_runtime::fs::Keep::Secret)
        .map_err(|e| format!("{}: {e}", file.display()))
}

fn is_declined(operator_dir: &Path, kb: &Path, repo_root: &Path) -> bool {
    let file = operator_dir.join(DECLINED_FILE);
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    let key = pair_key(kb, repo_root);
    text.lines().any(|l| l.trim() == key)
}

fn pair_key(kb: &Path, repo_root: &Path) -> String {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    format!("{}\t{}", canon(kb).display(), canon(repo_root).display())
}

fn is_kb_repo(ws: &Workspace, repo_git_dir: &Path) -> bool {
    let common = |git_dir: &Path| {
        let dir = std::fs::read_to_string(git_dir.join("commondir"))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .map(|rel| git_dir.join(rel))
            .unwrap_or_else(|| git_dir.to_path_buf());
        std::fs::canonicalize(&dir).unwrap_or(dir)
    };
    ws.repo
        .as_ref()
        .is_some_and(|kb| common(&kb.git_dir) == common(repo_git_dir))
}

/// Candidate project under the 26 Dec 2026 amendment (#1063):
/// 1. Never take the project from a run that came through the shared pointer.
/// 2. If this work tree or session explicitly made a run current, and that run
///    names exactly one KB project, use it. (If it names > 1, return None.)
/// 3. Otherwise, if the KB holds exactly one project, use it.
fn candidate_project(ws: &Workspace, session: &Session<'_>) -> Option<String> {
    if let Some((found, _)) = seat::current(ws, &ws.seat)
        && found.level != "shared"
        && let Some(projects) = run_projects(ws, &found.id)
    {
        if projects.len() > 1 {
            return None;
        }
        if let Some(one) = projects.first()
            && query::record(&session.conn, &format!("project:{one}"))
                .ok()
                .flatten()
                .is_some()
        {
            return Some(one.clone());
        }
    }
    let all = query::records(&session.conn, "kind = 'project' ORDER BY id", &[]).ok()?;
    if all.len() == 1 {
        let id = all[0].id.strip_prefix("project:").unwrap_or(&all[0].id);
        return (!id.is_empty()).then(|| id.to_owned());
    }
    None
}

/// Distinct non-empty project names on a run's `manifest.json`.
fn run_projects(ws: &Workspace, run_id: &str) -> Option<Vec<String>> {
    let run_dir = seat::find_run_dir(&ws.root, run_id)?;
    let text = std::fs::read_to_string(ws.root.join(run_dir).join("manifest.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let mut out = Vec::new();
    if let Some(one) = json
        .get("project")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        out.push(one.to_owned());
    }
    if let Some(arr) = json.get("projects").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item.as_str().filter(|s| !s.is_empty()) {
                out.push(s.to_owned());
            }
        }
    }
    out.sort();
    out.dedup();
    (!out.is_empty()).then_some(out)
}

fn slugify(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = true;
    for ch in name.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            slug.push(lower);
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_owned();
    if slug.is_empty() {
        "repo".to_owned()
    } else {
        slug
    }
}

fn fresh_slug(session: &Session<'_>, base: &str) -> Option<String> {
    if query::record(&session.conn, base).ok().flatten().is_none()
        && matches!(
            query::resolve(&session.conn, base).ok()?,
            query::Resolved::None
        )
    {
        return Some(base.to_owned());
    }
    for n in 2..=99 {
        let trial = format!("{base}-{n}");
        if query::record(&session.conn, &trial)
            .ok()
            .flatten()
            .is_none()
            && matches!(
                query::resolve(&session.conn, &trial).ok()?,
                query::Resolved::None
            )
        {
            return Some(trial);
        }
    }
    None
}

fn shell_word(text: &str) -> String {
    if text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests;
