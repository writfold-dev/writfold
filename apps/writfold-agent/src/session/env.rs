//! Host-written first-request environment block (#1422): gathered purely from
//! host-known state and lightweight file reads, with zero subprocesses.
//! Written once at session start; on resume, preserves the session's opening
//! mode from the first journaled `Configure` event so the prompt prefix stays
//! byte-identical across mid-session mode changes.
use super::Where;
use crate::{core_policy::CorePolicy, journal, provider::Environment};
use std::collections::BTreeSet;
use std::path::Path;
use writfold_core::native::approval::Mode;
use writfold_harness::{engine::Engine, event::Event};

/// Build the deterministic first-request environment block for this session.
pub(super) fn block(at: &Where, engine: &Engine, policy: &CorePolicy) -> String {
    let cwd = std::fs::canonicalize(&at.cwd).unwrap_or_else(|_| at.cwd.clone());
    let (mode, open_kept) = initial_mode(at, engine, policy);
    let roots = policy.roots.now();
    let env = Environment {
        work_tree: cwd.display().to_string(),
        git_branch: git_branch_from_head(&cwd),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        mode,
        open_kept,
        programs: found_programs(&cwd, &roots),
        checks: declared_checks(&cwd, &at.kb),
    };
    crate::provider::environment_block(&env)
}

/// Read the work tree's Git branch directly from its `HEAD` file (zero subprocesses).
fn git_branch_from_head(cwd: &Path) -> Option<String> {
    let repo = writfold_kb::workspace::find_repo(cwd).ok().flatten()?;
    let text = std::fs::read_to_string(repo.git_dir.join("HEAD")).ok()?;
    let line = text.lines().next()?.trim();
    if let Some(branch) = line.strip_prefix("ref: refs/heads/") {
        return Some(format!("branch {branch}"));
    }
    if line.len() >= 7 && line.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(format!("detached at {}", &line[..7]));
    }
    Some("unborn branch".to_owned())
}

/// Determine the opening `(mode, open_kept)` of the session. On resume, reads
/// the first `Event::Configure` in the journal so mid-session mode switches do
/// not invalidate the cached prompt prefix.
fn initial_mode(at: &Where, engine: &Engine, policy: &CorePolicy) -> (Mode, bool) {
    if engine.applied() > 0
        && let Some(repo) = policy.ws.repo.as_ref()
        && let Some(found) = first_journaled_mode(&journal::path(&repo.git_dir, &at.session))
    {
        return found;
    }
    let Ok(settings) = at.settings() else {
        return (at.mode.unwrap_or(Mode::Auto), false);
    };
    let files = settings.modes;
    let present = at.mode == Some(Mode::Open) || files.start == Some(Mode::Open);
    let ceiling = writfold_core::native::mode::ceiling(files.folder, files.project, present);
    let least = writfold_core::native::mode::stricter(Mode::Auto, ceiling);
    let mode = writfold_core::native::mode::start(at.mode, files.start, ceiling).unwrap_or(least);
    let open_kept = mode == Mode::Open && settings.standings.may_contain(mode);
    (mode, open_kept)
}

/// Read the opening mode from the first `Configure` event in the journal file.
fn first_journaled_mode(path: &Path) -> Option<(Mode, bool)> {
    let read = journal::view(path).ok().flatten()?;
    read.rows.iter().find_map(|line| {
        let journal::Line::Applied(Event::Configure(setup)) = line else {
            return None;
        };
        let set = setup.standings.modes;
        let least = writfold_core::native::mode::stricter(Mode::Auto, set.ceiling);
        let mode =
            writfold_core::native::mode::start(set.flag, set.file, set.ceiling).unwrap_or(least);
        let open_kept = mode == Mode::Open && setup.standings.may_contain(mode);
        Some((mode, open_kept))
    })
}

/// Project programs visible on the sandbox's `PATH` (including #1062 accepted roots).
fn found_programs(cwd: &Path, roots: &crate::roots::Roots) -> Vec<String> {
    let dirs = crate::roots::programs::dirs(roots);
    let mut found = Vec::new();
    for name in crate::roots::wanted(cwd) {
        if crate::roots::programs::find(name, &dirs).is_some()
            && !found.iter().any(|one| one == name)
        {
            found.push(name.to_owned());
        }
    }
    found
}

/// Declared gate checks from `.writfold/gates/*.toml` in the work tree or KB.
fn declared_checks(cwd: &Path, kb: &Path) -> Vec<String> {
    let mut names = BTreeSet::new();
    for base in [cwd, kb] {
        let Ok(entries) = std::fs::read_dir(base.join(".writfold/gates")) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("toml")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                && !stem.is_empty()
            {
                names.insert(stem.to_owned());
            }
        }
    }
    names.into_iter().take(8).collect()
}
