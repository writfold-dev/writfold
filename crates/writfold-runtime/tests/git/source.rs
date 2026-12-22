//! The independently authored #451 source inventory, before any rendering.
use super::support::*;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use writfold_domain::GitObjectFormat;
use writfold_runtime::fs::RelativePath;
use writfold_runtime::git::{GitBlob, GitBudgets, GitError};

fn capture(observed: std::result::Result<GitBlob, GitError>) -> Result<Vec<u8>> {
    let read = match observed {
        Err(GitError::MissingPath) => return Ok(b"absent".to_vec()),
        other => other?,
    };
    let mut bytes = Vec::new();
    write!(
        bytes,
        "{}\0{}\0{:o}\0{}\0{}\0",
        read.commit(),
        read.path().as_path().to_str().ok_or("fixture path")?,
        read.mode(),
        read.blob(),
        read.digest().as_str(),
    )?;
    bytes.extend_from_slice(read.bytes());
    Ok(bytes)
}

fn check(fixture: &Fixture, value: &str, name: &str, bytes: &[u8], wrong: bool) -> Result {
    let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/harness/witness/check.py");
    let mut child = Command::new("python3")
        .arg("-I")
        .arg(kit)
        .args(["--raw-source", value, name])
        .current_dir(&fixture.path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child.stdin.take().ok_or("fixture pipe")?.write_all(bytes)?;
    let output = child.wait_with_output()?;
    if wrong {
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(output.stdout, b"source mismatch\n");
    } else {
        assert!(output.status.success());
    }
    Ok(())
}

#[test]
fn raw_source_against_independent_inventory() -> Result {
    for format in [GitObjectFormat::Sha1, GitObjectFormat::Sha256] {
        for value in ["5", "50"] {
            let fixture = Fixture::new(format)?;
            let config = fixture.path.join("config");
            fs::write(&config, b"fallback=5\nold\n")?;
            fs::write(fixture.path.join("peer"), b"fallback=51\nother\n")?;
            fs::write(fixture.path.join("empty"), b"")?;
            let old = fixture.commit()?;
            fs::write(&config, format!("fallback={value}\nSYNTHETIC_PRIVATE\n"))?;
            let subject = fixture.commit()?;
            fixture.git(&["tag", "subject", subject.as_str()], &[])?;
            fs::write(&config, b"fallback=98\n")?;
            fixture.commit()?;
            fs::write(&config, b"fallback=99\n")?;
            let repo = fixture.repository(format)?;
            let file = executable_file()?;
            let git = executable(&file)?;
            for name in ["config", "peer", "empty", "missing"] {
                let path = RelativePath::new(name)?;
                let actual = repo.read_path(&git, &subject, &path, budgets()?, &ACTIVE);
                check(&fixture, value, name, &capture(actual)?, false)?;
            }
            let path = RelativePath::new("config")?;
            let previous = repo.read_path(&git, &old, &path, budgets()?, &ACTIVE);
            check(&fixture, value, "config", &capture(previous)?, true)?;
        }
    }
    Ok(())
}

#[test]
fn mode_belongs_to_the_tree_and_failures_are_not_absence() -> Result {
    let format = GitObjectFormat::Sha1;
    let fixture = Fixture::new(format)?;
    fs::create_dir(fixture.path.join("dir"))?;
    let file = fixture.path.join("dir/script");
    let bytes = b"\0raw\xff\r\n";
    fs::write(&file, bytes)?;
    symlink("script", fixture.path.join("dir/link"))?;
    let regular = fixture.commit()?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
    let executable_commit = fixture.commit()?;
    let blob = fixture.blob(bytes)?;
    let path = RelativePath::new("dir/script")?;
    let repo = fixture.repository(format)?;
    let pinned = executable_file()?;
    let git = executable(&pinned)?;
    for (rev, mode) in [(regular, 0o100644), (executable_commit, 0o100755)] {
        let entry = repo.lookup_blob(&git, &rev, &path, budgets()?, &ACTIVE)?;
        assert_eq!(entry.mode(), mode);
        for read in [
            repo.read_path(&git, &rev, &path, budgets()?, &ACTIVE)?,
            repo.read_blob(&git, &rev, &path, &blob, budgets()?, &ACTIVE)?,
        ] {
            assert_eq!(read.mode(), mode);
            assert_eq!(read.blob(), &blob);
            assert_eq!(read.bytes(), bytes);
        }
        let link = RelativePath::new("dir/link")?;
        assert!(matches!(
            repo.read_path(&git, &rev, &link, budgets()?, &ACTIVE),
            Err(GitError::ObjectType)
        ));
        let small = GitBudgets::new(
            count(65536)?,
            count(65536)?,
            count(1)?,
            std::time::Duration::from_secs(180),
        );
        assert!(matches!(
            repo.read_path(&git, &rev, &path, small, &ACTIVE),
            Err(GitError::Budget { .. })
        ));
        assert!(matches!(
            repo.read_path(&git, &rev, &path, budgets()?, &AtomicBool::new(true)),
            Err(GitError::Process(ProcessError::Cancelled))
        ));
    }
    Ok(())
}
