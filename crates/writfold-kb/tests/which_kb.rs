//! Which KB (#1676): one order over a table of folders and environments,
//! and the command line following it.
use std::path::{Path, PathBuf};
use writfold_kb::workspace::{Asked, Asker, Via, which};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A folder with `flag`, `var`, `above` and `home/kb` KBs, and a project
/// (a repository) inside `above` whose setting names `set`.
fn laid(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let top = std::env::temp_dir().join(format!("writfold-which-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    for kb in ["flag", "var", "set", "above", "home/kb"] {
        std::fs::create_dir_all(top.join(kb).join("inventory/assets"))?;
    }
    for dir in [
        "above/proj/.git",
        "above/proj/.writfold",
        "above/plain",
        "bare",
    ] {
        std::fs::create_dir_all(top.join(dir))?;
    }
    std::fs::write(
        top.join("above/proj/.writfold/kb.toml"),
        "# c\nkb = \"../../set\"\n",
    )?;
    Ok(top)
}

/// (flag, variable, directory, what is chosen or what the refusal says).
type Case = (
    &'static str,
    &'static str,
    &'static str,
    Result<(&'static str, Via), &'static str>,
);

#[test]
fn the_first_candidate_that_is_there_answers_and_a_named_one_never_falls_through() -> TestResult {
    let top = laid("table")?;
    let cases: [Case; 9] = [
        ("flag", "var", "above/proj", Ok(("flag", Via::Flag))),
        ("", "var", "above/proj", Ok(("var", Via::Variable))),
        (
            "",
            "",
            "above/proj",
            Ok(("above/proj/../../set", Via::Project)),
        ),
        ("", "", "above/plain", Ok(("above", Via::Above))),
        ("", "", "bare", Ok(("home/kb", Via::Home))),
        ("", "set", "bare", Ok(("set", Via::Variable))),
        (
            "gone",
            "var",
            "above/proj",
            Err("holds no inventory/assets/"),
        ),
        ("", "gone", "above/proj", Err("named by WRITFOLD_KB")),
        (
            "",
            "",
            "above/proj",
            Ok(("above/proj/../../set", Via::Project)),
        ),
    ];
    let home = top.join("home");
    let at = |name: &str| (!name.is_empty()).then(|| top.join(name));
    for (flag, variable, cwd, want) in cases {
        let (flag, variable) = (at(flag), at(variable));
        let got = which(Asked {
            flag: flag.as_deref(),
            variable: variable.as_deref(),
            cwd: &top.join(cwd),
            home: Some(&home),
            asker: Asker::Person,
        });
        match want {
            Ok((path, via)) => assert_eq!(got?, Some((top.join(path), via)), "{cwd}"),
            Err(says) => {
                let why = got.err().ok_or("accepted")?.to_string();
                assert!(why.contains(says), "{why}");
            }
        }
    }
    let nothing = which(Asked {
        flag: None,
        variable: Some(Path::new("")),
        cwd: &top.join("bare"),
        home: Some(&top.join("bare")),
        asker: Asker::Person,
    })?;
    assert_eq!(nothing, None);
    // A hook is answered as a person is, but never from `~/kb`.
    for (flag, variable, cwd, want) in cases {
        let (flag, variable) = (at(flag), at(variable));
        let got = which(Asked {
            flag: flag.as_deref(),
            variable: variable.as_deref(),
            cwd: &top.join(cwd),
            home: Some(&home),
            asker: Asker::Hook,
        });
        match want {
            Ok((_, Via::Home)) => assert_eq!(got?, None, "{cwd}"),
            Ok((path, via)) => assert_eq!(got?, Some((top.join(path), via)), "{cwd}"),
            Err(_) => assert!(got.is_err(), "{cwd}"),
        }
    }
    Ok(())
}

#[test]
fn a_project_setting_that_names_no_kb_refuses() -> TestResult {
    let top = laid("broken")?;
    let file = top.join("above/proj/.writfold/kb.toml");
    for (text, says) in [
        ("kb = \"gone\"\n", "kb init"),
        ("other = \"x\"\n", "no readable kb"),
        ("kb = x\n", "no readable kb"),
    ] {
        std::fs::write(&file, text)?;
        let got = which(Asked {
            flag: None,
            variable: None,
            cwd: &top.join("above/proj"),
            home: Some(&top.join("home")),
            asker: Asker::Person,
        });
        let why = got.err().ok_or("accepted")?.to_string();
        assert!(why.contains(says) && why.contains("kb.toml"), "{why}");
    }
    Ok(())
}
