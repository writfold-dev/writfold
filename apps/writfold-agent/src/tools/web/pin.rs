//! Pinning a fetched page (#677): when the KB declares one attached store
//! whose clone is on this machine, the snapshot is filed in that clone's
//! work tree, committed there by the host, and cited as the stores guide's
//! pair (the `web` source token and a `code` token at that commit), so a
//! changed page makes a delivery stale. With no such store the copy stays
//! under the git dir and its citation pins the source only. Tested only.
use std::path::{Path, PathBuf};
use writfold_fetch::snapshot::SUFFIX;
use writfold_harness::claim::Claimed;
use writfold_harness::wants::Act;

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

fn git(claimed: &Claimed, tree: &Path, args: &[&str]) -> Result<String, String> {
    claimed.of(Act::Kb)?;
    let out = writfold_runtime::git::host::command(tree)?
        .args([
            "-c",
            "user.name=writfold-web",
            "-c",
            "user.email=web@writfold.invalid",
        ])
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// Commit the copy and its record in the store, then print the pair for it.
pub fn commit_and_cite(
    claimed: &Claimed,
    (kb, at): (&Path, &Attached),
    rel: &str,
    url: &str,
) -> Result<String, String> {
    let record = format!("{rel}{SUFFIX}");
    git(claimed, &at.tree, &["add", "--", rel, &record])?;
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
