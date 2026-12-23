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
    assert!(crate::roots::only_the_registry(&shown, missed).is_some());
    assert!(crate::roots::only_the_registry(&shown, "exit 0").is_none());
    assert!(crate::roots::only_the_registry(&Roots::default(), missed).is_none());
}
