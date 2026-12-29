//! Differential parity tests comparing in-process `gix` reads against
//! supervised native `git` across regular/executable/symlink/submodule entries,
//! loose & packed objects, linked worktrees, index flags/stages/split-index,
//! and ref resolution (#1894, RFC 2026-12-29-gix-readonly-git).
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use writfold_domain::{ByteCount, GitObjectFormat, GitObjectId};
use writfold_runtime::fs::{ContainedRoot, PinnedFile, RelativePath};
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{
    GitBudgets, GitExecutable, KbRepository, gate_index, gate_index_native, gate_ls_tree,
    gate_ls_tree_native, gix_read, pinned_blobs, pinned_blobs_native, pinned_tree_and_links,
    pinned_tree_and_links_native, store_ls_tree, store_ls_tree_native,
};
use writfold_runtime::process::ProcessSupervisor;
use writfold_runtime::testdir::{self, Dir};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

static CANCELLED: AtomicBool = AtomicBool::new(false);

fn git_cmd(at: &Path, args: &[&str]) -> TestResult<String> {
    let out = testdir::command("git")
        .args(args)
        .current_dir(at)
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

fn budgets() -> TestResult<GitBudgets> {
    Ok(GitBudgets::new(
        ByteCount::try_from(64 * 1024 * 1024_u64)?,
        ByteCount::try_from(1024 * 1024_u64)?,
        ByteCount::try_from(16 * 1024 * 1024_u64)?,
        Duration::from_secs(30),
    ))
}

fn pin_host_git() -> TestResult<PinnedFile> {
    let resolved = std::fs::canonicalize("/usr/bin/git")?;
    let parent = resolved.parent().ok_or("git parent")?;
    let name = resolved.file_name().ok_or("git file name")?;
    let root = ContainedRoot::open(parent)?;
    Ok(root.pin(&RelativePath::new(Path::new(name))?)?)
}

fn admit_host_git<'a>(
    pinned: &'a PinnedFile,
    supervisor: &'a ProcessSupervisor,
) -> TestResult<GitExecutable<'a>> {
    Ok(GitExecutable::admit_for_process(
        pinned,
        ByteCount::try_from(64 * 1024 * 1024_u64)?,
        supervisor,
    )?)
}

fn build_fixture_repo(root: &Path) -> TestResult<(std::path::PathBuf, std::path::PathBuf)> {
    let sub = root.join("submod");
    std::fs::create_dir_all(&sub)?;
    git_cmd(&sub, &["init", "-q", "-b", "main"])?;
    std::fs::write(sub.join("inside.txt"), "submodule payload\n")?;
    git_cmd(&sub, &["add", "-A"])?;
    git_cmd(
        &sub,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "sub",
        ],
    )?;

    let main = root.join("main");
    std::fs::create_dir_all(main.join("dir/nested"))?;
    git_cmd(&main, &["init", "-q", "-b", "main"])?;
    std::fs::write(main.join("alpha.txt"), "plain text\n")?;
    std::fs::write(main.join("dir/nested/beta.bin"), [0_u8, 1, 2, 255, 10])?;
    let exe = main.join("run.sh");
    std::fs::write(&exe, "#!/bin/sh\necho hi\n")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))?;
        std::os::unix::fs::symlink("alpha.txt", main.join("link.txt"))?;
    }
    git_cmd(&main, &["add", "-A"])?;
    git_cmd(
        &main,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            sub.to_str().ok_or("sub path")?,
            "vendor/sub",
        ],
    )?;
    git_cmd(
        &main,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "initial",
        ],
    )?;
    Ok((main, sub))
}

fn assert_tree_and_blob_parity(
    exe: &GitExecutable<'_>,
    git_dir: &Path,
    commit: &GitObjectId,
) -> TestResult {
    let b = budgets()?;
    let gix_gate = gate_ls_tree(exe, git_dir, commit, b, &CANCELLED)?;
    let nat_gate = gate_ls_tree_native(exe, git_dir, commit, b, &CANCELLED)?;
    assert_eq!(gix_gate, nat_gate, "gate_ls_tree parity failed");

    let gix_sized = store_ls_tree(exe, git_dir, commit, b, &CANCELLED)?;
    let nat_sized = store_ls_tree_native(exe, git_dir, commit, b, &CANCELLED)?;
    assert_eq!(gix_sized, nat_sized, "store_ls_tree parity failed");

    let gix_pinned = pinned_tree_and_links(exe, git_dir, commit, b, &CANCELLED)?;
    let nat_pinned = pinned_tree_and_links_native(exe, git_dir, commit, b, &CANCELLED)?;
    assert_eq!(
        gix_pinned, nat_pinned,
        "pinned_tree_and_links parity failed"
    );
    assert_eq!(gix_pinned.1, vec!["vendor/sub".to_owned()]);

    let ids: Vec<GitObjectId> = gix_pinned.0.iter().map(|t| t.blob.clone()).collect();
    let gix_bytes = pinned_blobs(exe, git_dir, &ids, b, &CANCELLED)?;
    let nat_bytes = pinned_blobs_native(exe, git_dir, &ids, b, &CANCELLED)?;
    assert_eq!(gix_bytes, nat_bytes, "pinned_blobs parity failed");
    Ok(())
}

#[test]
fn gix_matches_native_git_on_loose_packed_symlinks_submodules_and_worktrees() -> TestResult {
    let dir = Dir::new("gix-parity-trees")?;
    let (main, _) = build_fixture_repo(dir.path())?;
    let pinned_git = pin_host_git()?;
    let supervisor = ProcessSupervisor::enable()?;
    let exe = admit_host_git(&pinned_git, &supervisor)?;
    let head_hex = git_cmd(&main, &["rev-parse", "HEAD"])?;
    let commit = GitObjectId::new(GitObjectFormat::Sha1, head_hex)?;
    let main_git = main.join(".git");

    // 1. Loose objects + HEAD ref resolution.
    assert_eq!(
        gix_read::resolve_ref(&main_git, "HEAD")?,
        Some(commit.clone())
    );
    assert_tree_and_blob_parity(&exe, &main_git, &commit)?;

    // 2. Packed objects (`git gc` + packed-refs).
    git_cmd(&main, &["gc", "-q", "--aggressive"])?;
    git_cmd(&main, &["pack-refs", "--all"])?;
    assert_eq!(
        gix_read::resolve_ref(&main_git, "HEAD")?,
        Some(commit.clone())
    );
    assert_tree_and_blob_parity(&exe, &main_git, &commit)?;

    // 3. Linked worktree (`commondir` resolution).
    let wt = dir.join("linked-wt");
    git_cmd(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            wt.to_str().ok_or("wt path")?,
            commit.as_str(),
        ],
    )?;
    let wt_git = Path::new(&git_cmd(&wt, &["rev-parse", "--absolute-git-dir"])?).to_path_buf();
    assert_eq!(
        gix_read::resolve_ref(&wt_git, "HEAD")?,
        Some(commit.clone())
    );
    assert_tree_and_blob_parity(&exe, &wt_git, &commit)?;
    Ok(())
}

#[test]
fn gix_index_matches_native_git_flags_stages_and_split_index() -> TestResult {
    let dir = Dir::new("gix-parity-index")?;
    let (main, _) = build_fixture_repo(dir.path())?;
    let pinned_git = pin_host_git()?;
    let supervisor = ProcessSupervisor::enable()?;
    let exe = admit_host_git(&pinned_git, &supervisor)?;
    let b = budgets()?;
    let git_dir = main.join(".git");
    let repo = KbRepository {
        git_dir: &git_dir,
        work_tree: Some(&main),
        programs: Programs::Off,
    };

    // Flag parity: assume-unchanged and skip-worktree.
    git_cmd(&main, &["update-index", "--assume-unchanged", "alpha.txt"])?;
    git_cmd(&main, &["update-index", "--skip-worktree", "run.sh"])?;
    let gix_idx = gate_index(&exe, repo, b, &CANCELLED)?;
    let nat_idx = gate_index_native(&exe, repo, b, &CANCELLED)?;
    assert_eq!(gix_idx, nat_idx, "index flags parity failed");
    assert!(gix_idx.iter().any(|e| e.path == "alpha.txt" && e.assumed));
    assert!(gix_idx.iter().any(|e| e.path == "run.sh" && e.skipped));

    // Split-index parity.
    git_cmd(&main, &["update-index", "--split-index"])?;
    let gix_split = gate_index(&exe, repo, b, &CANCELLED)?;
    let nat_split = gate_index_native(&exe, repo, b, &CANCELLED)?;
    assert_eq!(gix_split, nat_split, "split-index parity failed");

    // Unmerged stages 1..=3 parity.
    git_cmd(&main, &["update-index", "--no-split-index"])?;
    git_cmd(
        &main,
        &["update-index", "--no-assume-unchanged", "alpha.txt"],
    )?;
    git_cmd(&main, &["update-index", "--no-skip-worktree", "run.sh"])?;
    git_cmd(&main, &["checkout", "-qb", "side"])?;
    std::fs::write(main.join("alpha.txt"), "side change\n")?;
    git_cmd(
        &main,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qam",
            "side",
        ],
    )?;
    git_cmd(&main, &["checkout", "-q", "main"])?;
    std::fs::write(main.join("alpha.txt"), "main change\n")?;
    git_cmd(
        &main,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qam",
            "main",
        ],
    )?;
    let merge = testdir::command("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "merge", "side"])
        .current_dir(&main)
        .output()?;
    assert!(!merge.status.success(), "expected merge conflict");
    let gix_conflict = gate_index(&exe, repo, b, &CANCELLED)?;
    let nat_conflict = gate_index_native(&exe, repo, b, &CANCELLED)?;
    assert_eq!(gix_conflict, nat_conflict, "conflict stages parity failed");
    assert!(
        gix_conflict
            .iter()
            .any(|e| e.path == "alpha.txt" && e.stage == 2)
    );
    assert!(
        gix_conflict
            .iter()
            .any(|e| e.path == "alpha.txt" && e.stage == 3)
    );
    Ok(())
}
