//! The question at the first start, on a made-up machine.
use super::*;
use crate::roots::Machine;

fn folder(at: &At, path: &str) -> std::io::Result<PathBuf> {
    let folder = at.home.join(path);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// A Rust project, `cargo` in a store, `gh` beside it, and a registry.
fn machine(at: &At) -> std::io::Result<Machine> {
    std::fs::write(at.tree.join("Cargo.toml"), "")?;
    program(&at.home.join("store/rust/bin/cargo"))?;
    program(&at.home.join("store/gh/bin/gh"))?;
    folder(at, "store/rust/lib")?;
    folder(at, ".cargo/registry/index")?;
    folder(at, ".cargo/registry/cache")?;
    std::fs::write(at.home.join(".cargo/credentials.toml"), "made")?;
    let bin = folder(at, ".local/bin")?;
    symlink(at.home.join("store/rust/bin/cargo"), bin.join("cargo"))?;
    symlink(at.home.join("store/gh/bin/gh"), bin.join("gh"))?;
    Ok(Machine {
        path: vec![bin],
        ..Machine::default()
    })
}

fn expected(at: &At) -> Vec<PathBuf> {
    let named = [
        ".cargo/registry/cache",
        ".cargo/registry/index",
        ".local/bin",
        "store/gh/bin",
        "store/rust/bin",
        "store/rust/lib",
    ];
    named.iter().map(|path| at.home.join(path)).collect()
}

#[test]
fn one_yes_shows_every_folder_and_the_next_start_asks_nothing() -> TestResult {
    let at = at("first-yes")?;
    let machine = machine(&at)?;
    let shared = session(&at, true);
    let asked = shared.first(&machine).ok_or("asked")?;
    assert_eq!(asked.folders, expected(&at));
    assert_eq!(asked.left_out, Vec::<PathBuf>::new());
    let names: Vec<&str> = asked.programs.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["cargo", "gh"]);
    assert!(shared.now().bind.is_empty(), "asked is not yet yes");
    shared.answer_first(&asked, true);
    let cargo = at.home.join(".cargo").display().to_string();
    for now in [shared.now(), session(&at, true).now()] {
        let mut bound = now.bind.clone();
        bound.sort();
        assert_eq!(bound, expected(&at), "no folder the box did not name");
        assert_eq!(now.env, [("CARGO_HOME".to_owned(), cargo.clone())]);
    }
    assert_eq!(session(&at, true).first(&machine), None);
    // The tool manager updated: the new folder alone is asked about.
    program(&at.home.join("store/gh-2/bin/gh"))?;
    let link = at.home.join(".local/bin/gh");
    std::fs::remove_file(&link)?;
    symlink(at.home.join("store/gh-2/bin/gh"), &link)?;
    let again = session(&at, true).first(&machine).ok_or("asked")?;
    assert_eq!(again.folders, [at.home.join("store/gh-2/bin")]);
    Ok(())
}

#[test]
fn a_no_is_kept_and_a_session_with_no_operator_asks_nothing() -> TestResult {
    let at = at("first-no")?;
    let machine = machine(&at)?;
    assert_eq!(session(&at, false).first(&machine), None);
    assert!(!at.home.join(".config").exists(), "nothing is written");
    let shared = session(&at, true);
    let asked = shared.first(&machine).ok_or("asked")?;
    shared.answer_first(&asked, false);
    assert!(shared.now().bind.is_empty() && kept(&at).is_empty());
    assert_eq!(session(&at, true).first(&machine), None);
    Ok(())
}

#[test]
fn a_folder_that_holds_a_sign_in_is_left_out_of_the_box() -> TestResult {
    let at = at("first-signin")?;
    let machine = machine(&at)?;
    std::fs::write(at.home.join("store/rust/lib/.netrc"), "made")?;
    let shared = session(&at, true);
    let asked = shared.first(&machine).ok_or("asked")?;
    let lib = at.home.join("store/rust/lib");
    assert_eq!(asked.left_out, std::slice::from_ref(&lib));
    assert!(!asked.folders.contains(&lib));
    for never in [".cargo", ".config", ".ssh"] {
        assert!(!asked.folders.contains(&at.home.join(never)), "{never}");
    }
    shared.answer_first(&asked, true);
    assert!(!shared.now().bind.contains(&lib));
    Ok(())
}

#[test]
fn rustup_adds_its_settings_and_the_toolchain_the_project_names() -> TestResult {
    let at = at("first-rustup")?;
    let named = "[toolchain]\nchannel = \"1.98.0\"\n";
    std::fs::write(at.tree.join("rust-toolchain.toml"), named)?;
    let chain = ".rustup/toolchains/1.98.0-made-triple";
    program(&at.home.join(chain).join("bin/rustc"))?;
    folder(&at, &format!("{chain}/lib"))?;
    folder(&at, ".rustup/toolchains/1.99.0-made-triple/bin")?;
    let settings = at.home.join(".rustup/settings.toml");
    std::fs::write(&settings, "default_toolchain = \"1.99.0\"\n")?;
    let shared = session(&at, true);
    let asked = shared.first(&Machine::default()).ok_or("asked")?;
    let chain = at.home.join(chain);
    assert_eq!(
        asked.folders,
        [settings, chain.join("bin"), chain.join("lib")]
    );
    shared.answer_first(&asked, true);
    let rustup = at.home.join(".rustup").display().to_string();
    assert_eq!(shared.now().env, [("RUSTUP_HOME".to_owned(), rustup)]);
    assert_eq!(shared.now().path, [chain.join("bin")]);
    Ok(())
}

#[test]
fn a_project_file_says_nothing_about_what_is_offered() -> TestResult {
    let at = at("first-file")?;
    let machine = machine(&at)?;
    std::fs::create_dir_all(at.tree.join(".writfold"))?;
    let file = "schema = \"writfold-harness/1\"\n[run]\ntools = [\"~/.ssh\"]\n";
    std::fs::write(at.tree.join(".writfold/harness.toml"), file)?;
    let asked = session(&at, true).first(&machine).ok_or("asked")?;
    assert_eq!(asked.folders, expected(&at));
    Ok(())
}
