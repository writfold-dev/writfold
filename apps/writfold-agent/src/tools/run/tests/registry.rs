//! A shown cargo registry (#1062), on a made-up cargo home.
use super::*;
use crate::roots::Roots;

/// The three files of a cargo home that can hold a token.
const SECRET: [&str; 3] = ["credentials.toml", "credentials", "config.toml"];

#[test]
fn only_the_index_and_cache_are_shown_and_the_operators_home_is_not_written() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("run-registry").map_err(|e| e.to_string())?;
    let home = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    let cargo = home.join(".cargo");
    let (index, cache) = (cargo.join("registry/index"), cargo.join("registry/cache"));
    let write = |file: PathBuf, text: &str| std::fs::write(file, text).map_err(|e| e.to_string());
    for folder in [&index, &cache, &home.join(".config/writfold")] {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    for name in SECRET {
        write(cargo.join(name), &format!("made-secret-{name}"))?;
    }
    write(index.join("part"), "in the index\n")?;
    write(cache.join("part"), "in the cache\n")?;
    if !contained() {
        return Ok(());
    }
    let run = tool("registry")?;
    let tree = run.tree.display().to_string();
    write(
        home.join(".config/writfold/added-tool-roots"),
        &format!("{tree}\t{}\n{tree}\t{}\n", index.display(), cache.display()),
    )?;
    run.roots
        .open(Roots::default(), Some(home.clone()), &run.tree);
    let shown = run.roots.now();
    assert!(shown.path.is_empty(), "a registry holds no program");
    let at = cargo.display().to_string();
    assert_eq!(shown.env, [("CARGO_HOME".to_owned(), at)]);
    let line = "cat \"$CARGO_HOME\"/registry/index/part \"$CARGO_HOME\"/registry/cache/part; for f in credentials.toml credentials config.toml; do cat \"$CARGO_HOME/$f\"; done; mkdir \"$CARGO_HOME\"/registry/src && echo unpacked";
    let said = run.run_given(&call(line, serde_json::json!({})), &mut |_| {});
    for seen in ["in the index", "in the cache", "unpacked"] {
        assert!(said.text.contains(seen), "{}", said.text);
    }
    for name in SECRET {
        assert!(
            !said.text.contains(&format!("made-secret-{name}")),
            "{}",
            said.text
        );
        assert!(
            said.text.contains(&format!("{name}: No such file")),
            "{}",
            said.text
        );
    }
    assert!(
        !cargo.join("registry/src").exists(),
        "the operator's home was written"
    );
    Ok(())
}

#[test]
fn what_cargo_misses_is_said_only_where_the_registry_is_shown() {
    let missed = "error: no matching package named `itoa` found";
    let shown = Roots {
        bind: vec!["/home/made/.cargo/registry/index".into()],
        ..Roots::default()
    };
    let note_no_git = crate::roots::only_the_registry(&shown, missed).unwrap_or_default();
    assert!(
        note_no_git.contains("not git/db") && note_no_git.contains("CARGO_SOURCE_*"),
        "{note_no_git}"
    );
    let shown_with_git = Roots {
        bind: vec![
            "/home/made/.cargo/registry/index".into(),
            "/home/made/.cargo/git/db".into(),
        ],
        ..Roots::default()
    };
    let note_with_git =
        crate::roots::only_the_registry(&shown_with_git, missed).unwrap_or_default();
    assert!(
        note_with_git.contains("git/db only") && note_with_git.contains("CARGO_SOURCE_*"),
        "{note_with_git}"
    );
    assert!(crate::roots::only_the_registry(&shown, "exit 0").is_none());
    assert!(crate::roots::only_the_registry(&Roots::default(), missed).is_none());
}

/// #1107: a bare repository in `~/.cargo/git/db` whose Git config holds an
/// embedded remote credential (or include directive) must never be offered or
/// bound, and `~/.cargo/credentials*` / `config.toml` are never shown.
#[test]
fn git_db_with_secret_remote_is_never_shown() -> TestResult {
    let dir =
        writfold_runtime::testdir::Dir::new("run-git-db-secret").map_err(|e| e.to_string())?;
    let home = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    let tree = home.join("work/project");
    let git_db = home.join(".cargo/git/db");
    let repo = git_db.join("priv-0123456789abcdef");
    std::fs::create_dir_all(&tree).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&repo).map_err(|e| e.to_string())?;
    std::fs::write(
        repo.join("config"),
        "[remote \"origin\"]\n\turl = https://alice:super-secret-token@example.invalid/priv.git\n",
    )
    .map_err(|e| e.to_string())?;
    assert!(crate::roots::git_db_has_secret(&git_db));
    // Refused via manual `[run] tools`.
    let declared = crate::roots::Declared {
        tools: vec!["~/.cargo/git/db".into()],
        ..crate::roots::Declared::default()
    };
    assert!(
        Roots::resolve(&declared, &home, &tree).is_err(),
        "git/db with remote token must be refused"
    );
    // Refused even if previously written to added-tool-roots.
    std::fs::create_dir_all(home.join(".config/writfold")).map_err(|e| e.to_string())?;
    std::fs::write(
        home.join(".config/writfold/added-tool-roots"),
        format!("{}\t{}\n", tree.display(), git_db.display()),
    )
    .map_err(|e| e.to_string())?;
    let shared = crate::roots::Shared::default();
    shared.open(Roots::default(), Some(home), &tree);
    assert!(
        !shared.now().bind.contains(&git_db),
        "git/db with remote token must never bind"
    );
    Ok(())
}

/// Seed a minimal local Git dependency crate and a consumer crate in `app_tree`,
/// then fetch into `cargo_home` and remove `git/checkouts` so sandboxed cargo
/// must unpack from read-only `git/db`.
fn seed_git_dep_fixture(home: &Path, app_tree: &Path, cargo_home: &Path) -> TestResult {
    let dep = home.join("dep-crate");
    std::fs::create_dir_all(dep.join("src")).map_err(|e| e.to_string())?;
    std::fs::write(
        dep.join("Cargo.toml"),
        "[package]\nname = \"tinydep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(dep.join("src/lib.rs"), "pub fn answer() -> u32 { 42 }\n")
        .map_err(|e| e.to_string())?;
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "seed",
        ],
    ] {
        let status = writfold_runtime::testdir::command("git")
            .arg("-C")
            .arg(&dep)
            .args(args)
            .status()
            .map_err(|e| e.to_string())?;
        assert!(status.success(), "git {args:?} failed");
    }
    std::fs::create_dir_all(app_tree.join("src")).map_err(|e| e.to_string())?;
    std::fs::write(
        app_tree.join("Cargo.toml"),
        format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dependencies]\ntinydep = {{ git = \"file://{}\" }}\n",
            dep.display()
        ),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        app_tree.join("src/main.rs"),
        "fn main() { println!(\"{}\", tinydep::answer()); }\n",
    )
    .map_err(|e| e.to_string())?;
    let fetch = writfold_runtime::testdir::command("cargo")
        .arg("fetch")
        .current_dir(app_tree)
        .env("CARGO_HOME", cargo_home)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(
        fetch.status.success(),
        "cargo fetch failed: {}",
        String::from_utf8_lossy(&fetch.stderr)
    );
    let _ = std::fs::remove_dir_all(cargo_home.join("git/checkouts"));
    for name in SECRET {
        std::fs::write(cargo_home.join(name), format!("made-secret-{name}"))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Bind host `cargo`/`rustc` folders under real `$HOME` so the sandbox can run
/// `cargo check --offline`, plus a non-secret `CARGO_SOURCE_*` env var.
fn host_cargo_roots(cargo_home: &Path) -> Roots {
    let mut base = Roots::default();
    if let Some(real_home) = std::env::var_os("HOME").map(PathBuf::from) {
        let machine = crate::roots::Machine::here();
        for prog in ["cargo", "rustc"] {
            if let Some(path) = crate::roots::programs::find(prog, &machine.path)
                && let Ok(real) = std::fs::canonicalize(&path)
                && let Some(bin) = real.parent()
                && bin.starts_with(&real_home)
            {
                if !base.bind.contains(&bin.to_path_buf()) {
                    base.bind.push(bin.to_path_buf());
                    base.path.push(bin.to_path_buf());
                }
                if let Some(lib) = bin.parent().map(|p| p.join("lib")).filter(|p| p.is_dir())
                    && !base.bind.contains(&lib)
                {
                    base.bind.push(lib);
                }
            }
        }
        if let Some(rustup_home) = machine
            .rustup_home
            .or_else(|| Some(real_home.join(".rustup")))
            .filter(|p| p.is_dir())
            && let Some(first) = crate::roots::Shared::default().first(&crate::roots::Machine {
                path: machine.path,
                cargo_home: Some(cargo_home.to_path_buf()),
                rustup_home: Some(rustup_home),
                ..crate::roots::Machine::default()
            })
        {
            for folder in first.folders {
                if !base.bind.contains(&folder) {
                    base.bind.push(folder);
                }
            }
        }
    }
    base.env.push((
        "CARGO_SOURCE_CRATES_IO_REPLACE_WITH".to_owned(),
        "demo-mirror".to_owned(),
    ));
    base
}

/// #1107: a crate with a git dependency builds offline in the sandbox from a
/// made-up cargo home when `git/db` is shown read-only, while `checkouts` is
/// written only to sandbox tmpfs and no credential or config file is exposed.
#[test]
fn git_dependency_builds_offline_in_sandbox_without_exposing_secrets() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let dir = writfold_runtime::testdir::Dir::new("run-git-dep").map_err(|e| e.to_string())?;
    let home = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    let cargo_home = home.join(".cargo");
    let run = tool("git-dep-sandbox")?;
    seed_git_dep_fixture(&home, &run.tree, &cargo_home)?;
    let git_db = cargo_home.join("git/db");
    assert!(git_db.is_dir());

    std::fs::create_dir_all(home.join(".config/writfold")).map_err(|e| e.to_string())?;
    std::fs::write(
        home.join(".config/writfold/added-tool-roots"),
        format!("{}\t{}\n", run.tree.display(), git_db.display()),
    )
    .map_err(|e| e.to_string())?;
    run.roots
        .open(host_cargo_roots(&cargo_home), Some(home), &run.tree);
    let now = run.roots.now();
    assert!(
        now.env
            .contains(&("CARGO_HOME".to_owned(), cargo_home.display().to_string())),
        "{:?}",
        now.env
    );
    assert!(
        now.env.contains(&(
            "CARGO_SOURCE_CRATES_IO_REPLACE_WITH".to_owned(),
            "demo-mirror".to_owned()
        )),
        "{:?}",
        now.env
    );

    let probe = "echo replace=$CARGO_SOURCE_CRATES_IO_REPLACE_WITH; for f in credentials.toml credentials config.toml; do test -e \"$CARGO_HOME/$f\" && echo LEAK:$f || echo HIDDEN:$f; done";
    let probed = run.run_given(&call(probe, serde_json::json!({})), &mut |_| {});
    assert!(
        probed.text.contains("replace=demo-mirror"),
        "{}",
        probed.text
    );
    for name in SECRET {
        assert!(
            probed.text.contains(&format!("HIDDEN:{name}"))
                && !probed.text.contains(&format!("LEAK:{name}")),
            "{}",
            probed.text
        );
    }

    let check_cargo = run.run_given(
        &call("command -v cargo", serde_json::json!({})),
        &mut |_| {},
    );
    if check_cargo.status == writfold_harness::tool::Status::Ok {
        let built = run.run_given(
            &call(
                "CARGO_SOURCE_CRATES_IO_REPLACE_WITH= cargo check --offline --target-dir /tmp/target",
                serde_json::json!({}),
            ),
            &mut |_| {},
        );
        assert_eq!(
            built.status,
            writfold_harness::tool::Status::Ok,
            "offline cargo check of git dep failed in sandbox: {}",
            built.text
        );
        assert!(
            !cargo_home.join("git/checkouts").exists(),
            "operator's cargo home must not be written by sandboxed checkout"
        );
    }
    Ok(())
}
