//! Pinning a fetched page (#677): when the KB declares one attached store
//! whose clone is on this machine, the snapshot is filed in that clone's
//! work tree, committed there by the host, and cited as the stores guide's
//! pair (the `web` source token and a `code` token at that commit), so a
//! changed page makes a delivery stale. With no such store the copy stays
//! under the git dir and its citation pins the source only. Tested only.
use std::path::{Path, PathBuf};
use writfold_fetch::snapshot::{SUFFIX, parse_record_name};
use writfold_harness::claim::Claimed;
use writfold_harness::wants::Act;
use writfold_runtime::git::start::{self, Does};

/// The one attached store with a clone here: its name and work tree.
pub struct Attached {
    pub name: String,
    pub tree: PathBuf,
}

pub fn attached(kb: &Path, cwd: &Path) -> Option<Attached> {
    let ws = writfold_kb::workspace::discover(Some(kb), cwd).ok()?;
    let stores = writfold_kb::store::read(&ws.root).ok()?;
    let mut found = stores.iter().filter_map(|store| {
        let git_dir = writfold_kb::store::resolve(Some(&ws), store).git_dir?;
        let tree = writfold_kb::store::snapshot::work_tree(&git_dir)?;
        Some(Attached {
            name: store.name.clone(),
            tree,
        })
    });
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// `args`, the first of them the subcommand, in the store's clone.
fn git(claimed: &Claimed, tree: &Path, args: &[&str]) -> Result<String, String> {
    claimed.of(Act::Kb)?;
    let (subcommand, rest) = args.split_first().ok_or("no Git command")?;
    let does = match *subcommand {
        "add" | "commit" => Does::Writes(crate::filters::programs()),
        _ => Does::reading(subcommand, rest, crate::filters::programs()),
    };
    let out = start::operator(tree, does, subcommand)?
        .setting("user.name", "writfold-web")
        .setting("user.email", "web@writfold.invalid")
        .args(rest)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// Commit the copy and every snapshot/confirmation record beside it in the
/// store, then print the pair for it.
pub fn commit_and_cite(
    claimed: &Claimed,
    (kb, at): (&Path, &Attached),
    rel: &str,
    url: &str,
) -> Result<String, String> {
    let mut to_add = vec![rel.to_owned()];
    let full = at.tree.join(rel);
    if let (Some(dir), Some(base)) = (full.parent(), full.file_name()) {
        let base = base.to_string_lossy();
        let mut records: Vec<String> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let name = p.file_name()?.to_string_lossy().into_owned();
                let parsed = parse_record_name(&name)?;
                (parsed.file() == base.as_ref()
                    && std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_file()))
                .then(|| {
                    p.strip_prefix(&at.tree)
                        .ok()
                        .map(|r| r.to_string_lossy().into_owned())
                })
                .flatten()
            })
            .collect();
        records.sort();
        to_add.extend(records);
    }
    if to_add.len() == 1 {
        to_add.push(format!("{rel}{SUFFIX}"));
    }
    let mut args = vec!["add", "--"];
    args.extend(to_add.iter().map(String::as_str));
    git(claimed, &at.tree, &args)?;
    if git(claimed, &at.tree, &["diff", "--cached", "--quiet"]).is_err() {
        git(
            claimed,
            &at.tree,
            &["commit", "-q", "-m", &format!("web: {url}")],
        )?;
    }
    let args: Vec<String> = ["cite", "make", &at.name, rel, "1-1"]
        .map(str::to_owned)
        .into();
    let out = writfold_app::kb::main(&args, kb.to_path_buf());
    if out.code != 0 {
        let why = (out.stdout + &out.stderr).trim().to_owned();
        return Err(format!(
            "{why}; the copy is committed in {}: once its branch holds that commit, run `writfold kb cite make {} {rel} 1-1`",
            at.name, at.name
        ));
    }
    Ok(out.stdout.trim().to_owned())
}

pub(super) fn pin_fetched(
    kb: &std::path::Path,
    filing: Option<(&Attached, &writfold_harness::claim::Claimed<'_>)>,
    attached: Option<&Attached>,
    may_write: bool,
    rel: &str,
    key: &str,
) -> Result<String, String> {
    match (filing, attached) {
        (Some((at, claimed)), _) => commit_and_cite(claimed, (kb, at), rel, key)
            .map_err(|why| format!("not pinned ({why}); the citation above pins the source only")),
        (None, Some(at)) => {
            let why = if may_write {
                "the record was not allowed"
            } else {
                "this agent has no right to write"
            };
            Err(format!(
                "not filed in the attached store {}: {why}; the citation pins the source only",
                at.name
            ))
        }
        (None, None) => Err("the citation pins the source only (no attached store)".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Act, Claimed, git};
    use writfold_runtime::testdir::{self, Dir};

    /// The commit into an attached store runs no hook and no file system
    /// monitor of the store's (#1440).
    #[test]
    fn a_stores_hooks_and_monitor_are_not_run() -> Result<(), Box<dyn std::error::Error>> {
        let held = Dir::new("web-pin-hooks")?;
        let tree = std::fs::canonicalize(&held)?;
        let mark = tree.join(".git/ran");
        let plain = |args: &[&str]| {
            testdir::command("git")
                .args(args)
                .current_dir(&tree)
                .status()
        };
        assert!(plain(&["init", "-q"])?.success());
        let script = format!("#!/bin/sh\necho ran >> '{}'\n", mark.display());
        for name in ["pre-commit", "post-commit", "monitor"] {
            let file = tree.join(".git/hooks").join(name);
            std::fs::create_dir_all(tree.join(".git/hooks"))?;
            std::fs::write(&file, &script)?;
            let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
            std::fs::set_permissions(&file, mode)?;
        }
        let monitor = tree.join(".git/hooks/monitor");
        assert!(plain(&["config", "core.fsmonitor", &monitor.display().to_string()])?.success());
        std::fs::write(tree.join("page"), "text\n")?;
        let claimed = Claimed::unchecked(Act::Kb);
        git(&claimed, &tree, &["add", "--", "page"])?;
        git(&claimed, &tree, &["commit", "-q", "-m", "web"])?;
        assert!(!mark.exists(), "a program of the store ran");
        Ok(())
    }

    #[test]
    fn commit_and_cite_stages_confirmation_records_beside_the_copy()
    -> Result<(), Box<dyn std::error::Error>> {
        let held = Dir::new("web-pin-confirm")?;
        let tree = std::fs::canonicalize(&held)?;
        let plain = |args: &[&str]| {
            testdir::command("git")
                .args(args)
                .current_dir(&tree)
                .status()
        };
        assert!(plain(&["init", "-q"])?.success());
        std::fs::create_dir_all(tree.join("snapshots/a"))?;
        let body = b"hello\n";
        let sha = writfold_fetch::snapshot::sha256_hex(body);
        std::fs::write(tree.join("snapshots/a/body.txt"), body)?;
        let r1 = writfold_fetch::snapshot::Snapshot::new(
            "body.txt",
            &sha,
            6,
            "web",
            "https://example.org/a",
            "2026-12-26T09:00:00Z",
        );
        let r2 = writfold_fetch::snapshot::Snapshot::new(
            "body.txt",
            &sha,
            6,
            "web",
            "https://example.org/a",
            "2026-12-26T15:00:00Z",
        );
        std::fs::write(
            tree.join("snapshots/a/body.txt.snapshot.json"),
            r1.to_bytes(),
        )?;
        std::fs::write(
            tree.join("snapshots/a/body.txt.20261226T150000Z.snapshot.json"),
            r2.to_bytes(),
        )?;
        let claimed = Claimed::unchecked(Act::Kb);
        let at = super::Attached {
            name: "s".into(),
            tree: tree.clone(),
        };
        // `commit_and_cite` stages body + first + confirmation record even if KB cite fails.
        let _ = super::commit_and_cite(
            &claimed,
            (&tree, &at),
            "snapshots/a/body.txt",
            "https://example.org/a",
        );
        let files = git(&claimed, &tree, &["ls-files"])?;
        assert!(
            files.contains("snapshots/a/body.txt.20261226T150000Z.snapshot.json"),
            "{files}"
        );
        Ok(())
    }
}
