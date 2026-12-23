//! The question at the first start, on a made-up machine.
use super::*;
use crate::roots::{First, Machine};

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

/// The look runs beside the session: what was answered for a command while
/// it did is not asked about again.
#[test]
fn what_was_answered_after_the_look_is_not_asked() -> TestResult {
    let at = at("first-since")?;
    let machine = machine(&at)?;
    let shared = session(&at, true);
    let asked = shared.first(&machine).ok_or("asked")?;
    assert_eq!(shared.still(asked.clone()), Some(asked.clone()));
    shared.answer_first(&asked, true);
    assert_eq!(shared.still(asked), None);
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
    // With no rustup launcher on the path, nothing of rustup is named.
    assert_eq!(session(&at, true).first(&Machine::default()), None);
    let proxies = at.home.join(".cargo/bin");
    program(&proxies.join("rustup"))?;
    symlink(proxies.join("rustup"), proxies.join("rustc"))?;
    let machine = Machine {
        path: vec![proxies.clone()],
        ..Machine::default()
    };
    let shared = session(&at, true);
    let asked = shared.first(&machine).ok_or("asked")?;
    let chain = at.home.join(chain);
    assert_eq!(
        asked.folders,
        [
            proxies.clone(),
            settings,
            chain.join("bin"),
            chain.join("lib")
        ]
    );
    shared.answer_first(&asked, true);
    let rustup = at.home.join(".rustup").display().to_string();
    assert_eq!(shared.now().env, [("RUSTUP_HOME".to_owned(), rustup)]);
    assert_eq!(shared.now().path, [proxies, chain.join("bin")]);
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

#[test]
fn a_folder_left_out_is_looked_at_again_only_when_it_changed() -> TestResult {
    let at = at("first-left")?;
    let machine = machine(&at)?;
    let lib = at.home.join("store/rust/lib");
    folder(&at, "store/rust/lib/deep")?;
    std::fs::write(lib.join("deep/.netrc"), "made")?;
    let left = |asked: Option<First>| asked.map(|a| a.left_out);
    let out = Some(vec![lib.clone()]);
    assert_eq!(left(session(&at, true).first(&machine)), out);
    // Gone from inside: the folder itself did not change, so no new walk.
    std::fs::remove_file(lib.join("deep/.netrc"))?;
    assert_eq!(left(session(&at, true).first(&machine)), out);
    std::fs::write(lib.join("changed"), "")?;
    assert_eq!(left(session(&at, true).first(&machine)), Some(Vec::new()));
    Ok(())
}

#[test]
fn a_yes_counts_and_keeps_only_what_may_still_be_shown() -> TestResult {
    let at = at("first-late")?;
    let machine = machine(&at)?;
    let shared = session(&at, true);
    let asked = shared.first(&machine).ok_or("asked")?;
    // A sign-in appears while the box is open.
    let lib = at.home.join("store/rust/lib");
    std::fs::write(lib.join(".netrc"), "made")?;
    let said = shared.answer_first(&asked, true);
    let expected = "5 folders shown read-only in this project until you remove them; \
                    not shown, since it may no longer be: ~/store/rust/lib";
    assert_eq!(said, expected);
    assert!(!shared.now().bind.contains(&lib));
    assert!(!kept(&at).contains("store/rust/lib"), "not kept as a yes");
    Ok(())
}

#[test]
fn the_first_box_names_the_bin_of_npms_package_and_not_the_lib_around_it() -> TestResult {
    let at = at("first-inside")?;
    std::fs::write(at.tree.join("package.json"), "{}")?;
    let real = at.home.join("node/lib/node_modules/npm/bin/npm-cli.js");
    program(&real)?;
    std::fs::write(at.home.join("node/lib/node_modules/npm/.npmrc"), "made")?;
    let bin = folder(&at, "node/bin")?;
    symlink(&real, bin.join("npm"))?;
    let machine = Machine {
        path: vec![bin.clone()],
        ..Machine::default()
    };
    let asked = session(&at, true).first(&machine).ok_or("asked")?;
    assert!(asked.left_out.is_empty(), "{:?}", asked.left_out);
    let inner = at.home.join("node/lib/node_modules/npm/bin");
    assert_eq!(asked.folders, [bin, inner]);
    Ok(())
}

/// `cargo test --release ... -- --ignored --nocapture how_long_the_look_takes`
#[test]
#[ignore = "a measurement, not a check"]
fn how_long_the_look_takes() -> TestResult {
    let at = at("first-time")?;
    let machine = machine(&at)?;
    let fill = |path: &str, files: usize| -> std::io::Result<()> {
        let into = folder(&at, path)?;
        (0..files).try_for_each(|n| std::fs::write(into.join(format!("f{n}")), ""))
    };
    for path in ["store/rust/bin", "store/gh/bin", ".cargo/registry/index"] {
        fill(path, 5_000)?;
    }
    fill(".cargo/registry/cache", 5_000)?;
    fill(".local/bin", 5_000)?;
    fill("store/rust/lib", 49_999)?;
    for run in 1..=3 {
        let from = std::time::Instant::now();
        let asked = session(&at, true).first(&machine);
        println!("run {run}: {:?}, asked {}", from.elapsed(), asked.is_some());
    }
    Ok(())
}

/// A git dependency's database (#1107): the ones the lock file names are
/// asked for, each by name; one whose Git files hold a sign-in in a URL is
/// left out, also after a yes.
#[test]
fn git_databases_of_the_lock_file_are_asked_for_and_one_with_a_sign_in_never() -> TestResult {
    let at = at("first-git")?;
    let machine = machine(&at)?;
    let source = |repo: &str| format!("source = \"git+https://host/{repo}?branch=main#0123\"\n");
    let lock = source("me/clean.git") + &source("me/token") + &source("me/packed");
    std::fs::write(at.tree.join("Cargo.lock"), lock)?;
    let db = |name: &str, file: &str, url: &str| -> std::io::Result<PathBuf> {
        let db = folder(&at, &format!(".cargo/git/db/{name}-0123abcd"))?;
        std::fs::write(db.join(file), format!("0123\t\t{url}\n"))?;
        Ok(db)
    };
    // As git writes it, and as the lock file spells it otherwise.
    let clean = db(
        "clean",
        "FETCH_HEAD",
        "branch 'main' of https://HOST/me/clean/",
    )?;
    let token = db("token", "FETCH_HEAD", "https://u:secret@host/me/token")?;
    let packed = db("packed", "packed-refs", "https://secret@host/me/packed")?;
    db("other", "FETCH_HEAD", "https://host/me/other")?;
    // Of a name the lock file has, and another owner's: another repository.
    let theirs = folder(&at, ".cargo/git/db/clean-9999ffff")?;
    std::fs::write(
        theirs.join("FETCH_HEAD"),
        "0123\t\thttps://host/you/clean\n",
    )?;
    // And one that does not say where it came from.
    let mute = folder(&at, ".cargo/git/db/clean-0000aaaa")?;

    let shared = session(&at, true);
    let asked = shared.first(&machine).ok_or("asked")?;
    let dbs: Vec<&PathBuf> = (asked.folders.iter())
        .filter(|folder| folder.starts_with(at.home.join(".cargo/git")))
        .collect();
    assert_eq!(dbs, [&clean]);
    assert_eq!(asked.untold, [mute]);
    assert_eq!(asked.left_out, [packed, token.clone()]);
    shared.answer_first(&asked, true);
    let now = session(&at, true).now();
    assert!(now.bind.contains(&clean), "{:?}", now.bind);
    assert!(!now.bind.contains(&token), "{:?}", now.bind);
    // A later fetch wrote a sign-in into one that was shown: the next
    // command of this session does not see it, nor does the next session.
    let fetched = |url: &str| std::fs::write(clean.join("FETCH_HEAD"), format!("0123\t\t{url}\n"));
    fetched("https://host/me/clean")?;
    assert!(shared.now().bind.contains(&clean));
    fetched("https://u:secret@host/me/clean")?;
    assert!(
        !shared.now().bind.contains(&clean),
        "{:?}",
        shared.now().bind
    );
    let next = session(&at, true).now();
    assert!(!next.bind.contains(&clean), "{:?}", next.bind);
    Ok(())
}
