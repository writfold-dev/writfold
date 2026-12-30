use super::*;

type TestResult = Result<(), String>;

/// The guard, and the canonical path of the directory it keeps.
fn dir(name: &str) -> Result<(writfold_runtime::testdir::Dir, PathBuf), String> {
    let at =
        writfold_runtime::testdir::Dir::new(&format!("roots-{name}")).map_err(|e| e.to_string())?;
    let canon = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
    Ok((at, canon))
}

const FILE: &str = "# tools\nschema = \"writfold-harness/1\"\n\n[run]\ntools = [\"~/.cargo/bin\", \"/opt/x\"]\nenv = [\"CARGO_HOME\"]\n";

#[test]
fn a_file_is_read_exactly_and_anything_else_is_refused() {
    let declared = parse(FILE);
    assert_eq!(
        declared,
        Ok(Declared {
            tools: vec!["~/.cargo/bin".into(), "/opt/x".into()],
            env: vec!["CARGO_HOME".into()],
            ..Declared::default()
        })
    );
    for bad in [
        "[run]\ntools = []\n",
        "schema = \"writfold-harness/1\"\n[run]\nwrite = [\"/\"]\n",
        "schema = \"writfold-harness/1\"\ntools = [\"/a\"]\n",
        "schema = \"writfold-harness/1\"\n[run]\ntools = [a]\n",
        // Invalid TOML refused with line+column (#1677): doubled comma, duplicate key.
        "schema = \"writfold-harness/1\"\n[run]\ntools = [\"/a\",,\"/b\"]\n",
        "schema = \"writfold-harness/1\"\n[run]\ntools = [\"/a\"]\ntools = [\"/b\"]\n",
    ] {
        assert!(parse(bad).is_err(), "{bad:?} was accepted");
    }
    // The 5 valid-TOML cases from #1677 parse cleanly through writfold_sources::defs.
    let valid_cases = [
        "schema = \"writfold-harness/1\"\n[never]\nscopes = [\"network\"] # no network here\n",
        "schema = \"writfold-harness/1\"\n[never]\nscopes = [\n  \"outside:git push\",\n]\n",
        "schema = \"writfold-harness/1\"\n[never]\nscopes = ['outside:git push']\n",
        "schema = \"writfold-harness/1\"\n[never]\nscopes = [\"outside:git commit -m a,b\"]\n",
        "schema = \"writfold-harness/1\"\n[never] # x\nscopes = [\"network\"]\n",
    ];
    for case in valid_cases {
        assert!(
            parse(case).is_ok(),
            "valid TOML refused: {case:?}: {:?}",
            parse(case)
        );
    }
}

#[test]
fn the_digest_follows_the_list() {
    let a = parse(FILE).unwrap_or_default();
    let mut b = a.clone();
    assert_eq!(a.digest(), b.digest());
    b.tools.push("/opt/y".into());
    assert_ne!(a.digest(), b.digest());
    let swapped = Declared {
        tools: a.env.clone(),
        env: a.tools.clone(),
        ..Declared::default()
    };
    assert_ne!(a.digest(), swapped.digest());
}

#[test]
fn roots_that_are_home_or_hold_the_tree_are_refused_and_credentials_are_found() -> TestResult {
    let (_guard, home) = dir("home")?;
    let tree = home.join("work/repo");
    std::fs::create_dir_all(&tree).map_err(|e| e.to_string())?;
    let tools = home.join(".tools/bin");
    std::fs::create_dir_all(&tools).map_err(|e| e.to_string())?;
    std::fs::write(home.join(".tools/credentials.toml"), "token").map_err(|e| e.to_string())?;
    let declared = |roots: &[&str]| Declared {
        tools: roots.iter().map(|r| (*r).to_owned()).collect(),
        env: Vec::new(),
        ..Declared::default()
    };
    for refused in [
        &["~/"][..],
        &["/"],
        &["~/work"],
        &["~/work/repo"],
        &["~/../x"],
    ] {
        let got = Roots::resolve(&declared(refused), &home, &tree);
        assert!(got.is_err(), "{refused:?} was accepted");
    }
    let ok = Roots::resolve(&declared(&["~/.tools", "~/.absent"]), &home, &tree)?;
    assert_eq!(ok.bind, [home.join(".tools")]);
    assert_eq!(ok.path, [home.join(".tools/bin")]);
    assert_eq!(ok.masked, [home.join(".tools/credentials.toml")]);
    Ok(())
}

#[test]
fn an_unaccepted_list_binds_nothing_and_an_accepted_one_binds() -> TestResult {
    let (_guard, home) = dir("accept")?;
    let tree = home.join("repo");
    let tools = home.join(".tools");
    for at in [&tree.join(".writfold"), &tools] {
        std::fs::create_dir_all(at).map_err(|e| e.to_string())?;
    }
    let file = tree.join(".writfold/harness.toml");
    std::fs::write(
        &file,
        "schema = \"writfold-harness/1\"\n[run]\ntools = [\"~/.tools\"]\n",
    )
    .map_err(|e| e.to_string())?;
    let waiting = for_session(std::slice::from_ref(&file), &tree, &home);
    assert!(waiting.bind.is_empty() && waiting.waiting.is_some() && waiting.problem.is_none());
    let digest = waiting.waiting.unwrap_or_default();
    accept(&home, &digest).map_err(|e| e.to_string())?;
    let bound = for_session(std::slice::from_ref(&file), &tree, &home);
    assert_eq!(bound.bind, [tools]);
    assert!(bound.waiting.is_none());
    // A changed list asks again.
    std::fs::write(
        &file,
        "schema = \"writfold-harness/1\"\n[run]\ntools = [\"~/.tools\", \"~/.more\"]\n",
    )
    .map_err(|e| e.to_string())?;
    let changed = for_session(std::slice::from_ref(&file), &tree, &home);
    assert!(changed.bind.is_empty() && changed.waiting.is_some());
    // A file that cannot be read widens nothing.
    std::fs::write(&file, "[run]\ntools = [\"/\"]\n").map_err(|e| e.to_string())?;
    let broken = for_session(std::slice::from_ref(&file), &tree, &home);
    assert!(broken.bind.is_empty() && broken.problem.is_some());
    Ok(())
}
