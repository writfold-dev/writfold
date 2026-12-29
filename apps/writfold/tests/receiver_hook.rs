//! The receiver's pre-receive hook (#64, #376,
//! `docs/guide/recipes/receiver/pre-receive`), on a bare repository
//! (`docs/guide/recipes/receiver-rehearsal.sh`): a candidate that passes the
//! required gate lands with `received=yes`; a candidate that fails it is
//! refused whether it weakens the gate's definition (the definitions), drops
//! it from the required set (the required set), carries a forged receipt and
//! a plan that skips it (the evidence), or rewrites its own copy of the hook
//! (the procedure), because `handoff receive` reads the policy from the
//! protected ref, runs its gates itself into its own KB and judges that run;
//! deleting the protected branch is refused; a push to another branch is not
//! judged.
mod own_home;
use std::path::Path;

#[path = "scratch/mod.rs"]
mod scratch;
use scratch::Dir;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Test the binary exits independently of the hook's nonzero-exit mapping.
fn invalid_updates(dir: &Path) -> Result {
    let repo = dir.join("service.git");
    let kb = dir.join("receiver-kb");
    let main = "refs/heads/main";
    let pin = |name| -> Result<String> {
        let out = crate::own_home::command("git")
            .current_dir(&repo)
            .args(["rev-parse", name])
            .output()?;
        assert!(out.status.success());
        Ok(String::from_utf8(out.stdout)?.trim().to_owned())
    };
    let old = pin(main)?;
    let new = pin("refs/heads/wip")?;
    let runs = || -> std::io::Result<usize> {
        let mut count = 0;
        for entry in std::fs::read_dir(kb.join("runs"))? {
            let path = entry?.path();
            if path.join("manifest.json").is_file() {
                count += 1;
            } else if path.is_dir() {
                count += std::fs::read_dir(path)?.count();
            }
        }
        Ok(count)
    };
    let before = runs()?;
    assert_eq!(before, 5, "one run per judged update");
    for (protected, was, candidate) in [
        (main, &old, old.as_str()),
        (main, &old, main),
        (main, &new, old.as_str()),
        ("refs/heads/main^0", &old, new.as_str()),
        ("refs/heads/missing", &old, new.as_str()),
    ] {
        let out = crate::own_home::command(env!("CARGO_BIN_EXE_writfold"))
            .current_dir(&repo)
            .args(["kb", "handoff", "receive", "--kb"])
            .arg(&kb)
            .args([
                "--protected",
                protected,
                "--old",
                was,
                "--candidate",
                candidate,
            ])
            .env("TMPDIR", dir)
            .output()?;
        assert_eq!(out.status.code(), Some(3), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
    }
    assert_eq!(runs()?, before);
    for entry in std::fs::read_dir(dir)? {
        assert!(
            !entry?
                .file_name()
                .to_string_lossy()
                .starts_with("writfold-receive-")
        );
    }
    Ok(())
}

/// Run the rehearsal; its whole output.
fn rehearse() -> Result<String> {
    let scratch = Dir::new("receiver")?;
    let dir = scratch.join("run");
    let bin = scratch.join("bin");
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = crate::own_home::command("sh")
        .arg(root.join("docs/guide/recipes/receiver-rehearsal.sh"))
        .arg(&dir)
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_SESSION")
        .env_remove("WRITFOLD_KB_WORK")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        invalid_updates(&dir)?;
    }
    assert!(out.status.success(), "{text}");
    Ok(text)
}

#[test]
fn the_hook_lands_a_passing_candidate_and_refuses_every_way_around_the_gate() -> Result {
    let text = rehearse()?;
    let section = |title: &str| -> String {
        (text.split("\n## ").find(|s| s.starts_with(title)))
            .unwrap_or_default()
            .to_owned()
    };
    let landed = |s: &str| {
        s.lines()
            .find_map(|l| l.strip_prefix("landed="))
            .map(str::to_owned)
    };
    let creation = section("a push that creates the protected branch");
    assert!(creation.contains("cannot be created"), "{text}");
    let first = landed(&section("a candidate that passes"));
    let passed = section("a candidate that passes");
    assert!(passed.contains("handoff=accepted"), "{text}");
    assert!(passed.contains("received=yes"), "{text}");
    assert!(
        passed
            .contains("origins: required=approved definitions=approved procedure=own evidence=own"),
        "{passed}"
    );
    assert!(
        passed.contains("this call ran the required gates; the launcher and private KB are the receiver's responsibility"),
        "{passed}"
    );
    for title in [
        "a candidate that fails and weakens the gate",
        "a candidate that drops the gate from the required set",
        "a candidate that carries a forged receipt",
        "a candidate that rewrites its own copy of the hook",
    ] {
        let s = section(title);
        assert!(
            s.contains("handoff test [refused] not-passed"),
            "{title}: {s}"
        );
        assert!(s.contains("pre-receive: refused:"), "{title}: {s}");
        assert!(s.contains("received=no"), "{title}: {s}");
        assert_eq!(landed(&s), first, "{title}: main moved\n{s}");
    }
    let deleted = section("a push that deletes the protected branch");
    assert!(deleted.contains("pre-receive: refused:"), "{deleted}");
    assert!(deleted.contains("cannot be deleted"), "{deleted}");
    assert_eq!(landed(&deleted), first, "main was deleted\n{deleted}");
    let wip = section("a push to another branch");
    assert!(!wip.contains("pre-receive"), "{wip}");
    assert!(!wip.contains("wip= "), "{wip}");
    Ok(())
}

#[test]
fn receive_requires_the_update_and_cannot_take_a_policy_or_run() -> Result {
    for (verb, bad, flag) in [
        (
            "receive",
            vec!["--protected", "refs/heads/main", "--candidate", "HEAD"],
            "--old",
        ),
        ("receive", vec!["--policy", "main"], "--policy"),
        ("receive", vec!["--run", "old-run"], "--run"),
        ("check", vec!["--old", "HEAD"], "--old"),
        ("check", vec!["--project", "service"], "--project"),
    ] {
        let output = crate::own_home::command(env!("CARGO_BIN_EXE_writfold"))
            .args(["kb", "handoff", verb])
            .args(bad)
            .output()?;
        assert_eq!(output.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(flag),
            "{output:?}"
        );
        assert!(output.stdout.is_empty());
    }
    Ok(())
}
