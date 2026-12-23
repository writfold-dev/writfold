//! The folder a program loads from (#1062), on a made-up store.
use super::*;

/// A store folder with a name as long as a package manager's.
const STORE: &str =
    ".local/share/store/0123456789012345678901234567890123456789012345678901234567890123";

/// `~/.local/bin/rustc`, a link into a store folder with `bin` and `lib`.
fn installed(at: &At) -> std::io::Result<(PathBuf, PathBuf, PathBuf)> {
    let (bin, lib) = (
        at.home.join(STORE).join("bin"),
        at.home.join(STORE).join("lib"),
    );
    program(&bin.join("rustc"))?;
    std::fs::create_dir_all(&lib)?;
    let link = at.home.join(".local/bin/rustc");
    std::fs::create_dir_all(at.home.join(".local/bin"))?;
    symlink(bin.join("rustc"), &link)?;
    Ok((link, bin, lib))
}

#[test]
fn the_lib_beside_the_real_program_is_named_and_shown_and_no_more() -> TestResult {
    let at = at("lib")?;
    let (link, bin, lib) = installed(&at)?;
    // Beside the link too, and not what the program loads from.
    std::fs::create_dir_all(at.home.join(".local/lib"))?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &link).ok_or("asked")?;
    assert_eq!(
        words,
        "gh is installed at ~/.local/bin, a link into ~/.local/share/store/0123456789012345678901234567890123456789012345678901234567890123/bin; it loads from lib beside it. Show these folders read-only in this project, until you remove them?"
    );
    shared.answer(&words, "Yes");
    let near = at.home.join(".local/bin");
    let shown = [near.clone(), bin.clone(), lib.clone()];
    assert_eq!(shared.now().bind, shown);
    assert_eq!(
        shared.now().path,
        [near, bin],
        "a lib is not looked for programs"
    );
    let next = session(&at, true);
    assert_eq!(next.now().bind, shown);
    assert!(!next.now().path.contains(&lib));
    Ok(())
}

#[test]
fn a_yes_from_before_asks_about_the_lib_alone() -> TestResult {
    let at = at("lib-later")?;
    let (link, bin, lib) = installed(&at)?;
    super::super::keep(&at.home, &at.tree, &[at.home.join(".local/bin"), bin], true)?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &link).ok_or("asked")?;
    assert!(
        words.starts_with("gh loads from ~/.local/share/store/"),
        "{words}"
    );
    assert!(words.contains("Show that folder"), "{words}");
    shared.answer(&words, "Yes");
    assert!(shared.now().bind.contains(&lib));
    Ok(())
}

#[test]
fn a_lib_of_home_a_linked_lib_and_one_with_a_sign_in_are_not_shown() -> TestResult {
    // `~/bin` beside `~/lib`: the prefix is home.
    let at = at("lib-never")?;
    let own = at.home.join("bin/gh");
    program(&own)?;
    std::fs::create_dir_all(at.home.join("lib"))?;
    // A `lib` that is a link into the folder of keys.
    let linked = at.home.join("linked/bin/gh");
    program(&linked)?;
    std::fs::create_dir_all(at.home.join(".ssh"))?;
    symlink("../.ssh", at.home.join("linked/lib"))?;
    // A `lib` that holds a sign-in.
    let signed = at.home.join("signed/bin/gh");
    program(&signed)?;
    std::fs::create_dir_all(at.home.join("signed/lib/x"))?;
    std::fs::write(at.home.join("signed/lib/x/.netrc"), "")?;
    for (file, folder, left_out) in [
        (own, "bin", false),
        (linked, "linked/bin", false),
        (signed, "signed/bin", true),
    ] {
        let shared = session(&at, true);
        let words = asked(&shared, 1, &file).ok_or("asked")?;
        assert_eq!(words.contains("may not be shown"), left_out, "{words}");
        shared.answer(&words, "Yes");
        assert_eq!(shared.now().bind, [at.home.join(folder)], "{words}");
        std::fs::remove_file(at.home.join(".config/writfold/added-tool-roots"))?;
    }
    Ok(())
}

/// A toolchain that brings its compiler: `bin` holds a `cc`.
#[test]
fn a_compiler_beside_the_program_names_libexec_and_the_c_libraries() -> TestResult {
    let at = at("toolchain")?;
    let (link, bin, lib) = installed(&at)?;
    let prefix = at.home.join(STORE);
    let triple = format!("{}-made-linux-gnu", std::env::consts::ARCH);
    for more in ["libexec", triple.as_str(), "share", "other-linux-gnu"] {
        std::fs::create_dir_all(prefix.join(more))?;
    }
    // With no `cc` the two are not looked for.
    let without = session(&at, true);
    let words = asked(&without, 1, &link).ok_or("asked")?;
    assert!(!words.contains("libexec"), "{words}");
    program(&bin.join("cc"))?;
    let shared = session(&at, true);
    let words = asked(&shared, 2, &link).ok_or("asked")?;
    assert!(
        words.contains(&format!(
            "it loads from lib, libexec and {triple} beside it"
        )),
        "{words}"
    );
    shared.answer(&words, "Yes");
    let near = at.home.join(".local/bin");
    let shown = [
        near.clone(),
        bin.clone(),
        lib,
        prefix.join("libexec"),
        prefix.join(&triple),
    ];
    assert_eq!(shared.now().bind, shown);
    assert_eq!(shared.now().path, [near, bin]);
    Ok(())
}

/// `yarn` is a link into `lib/node_modules`, and loads from `lib` itself.
#[test]
fn a_program_that_lies_in_the_lib_beside_its_link_names_that_lib() -> TestResult {
    let at = at("yarn")?;
    let prefix = at.home.join(".nvm/versions/node/v24");
    program(&prefix.join("lib/node_modules/yarn/bin/yarn.js"))?;
    std::fs::create_dir_all(prefix.join("bin"))?;
    let npm = prefix.join("bin/npm");
    symlink("../lib/node_modules/yarn/bin/yarn.js", &npm)?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &npm).ok_or("asked")?;
    assert_eq!(
        words,
        "gh is installed at ~/.nvm/versions/node/v24/bin; it loads from lib beside it. Show these folders read-only in this project, until you remove them?"
    );
    shared.answer(&words, "Yes");
    assert_eq!(shared.now().bind, [prefix.join("bin"), prefix.join("lib")]);
    Ok(())
}

/// npm's package holds an `.npmrc` of its own (#1112): the parts it runs
/// from are named, and neither the package nor the `lib` around it.
#[test]
fn npm_names_the_parts_of_its_package_and_no_folder_with_its_npmrc() -> TestResult {
    let at = at("npm")?;
    let prefix = at.home.join(".nvm/versions/node/v24");
    let package = prefix.join("lib/node_modules/npm");
    program(&package.join("bin/npm-cli.js"))?;
    for folder in ["lib", "node_modules"] {
        std::fs::create_dir_all(package.join(folder))?;
    }
    for file in ["index.js", "package.json", ".npmrc"] {
        std::fs::write(package.join(file), "made")?;
    }
    std::fs::create_dir_all(prefix.join("bin"))?;
    let npm = prefix.join("bin/npm");
    symlink("../lib/node_modules/npm/bin/npm-cli.js", &npm)?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &npm).ok_or("asked")?;
    shared.answer(&words, "Yes");
    let part = |name: &str| package.join(name);
    let shown = [
        prefix.join("bin"),
        part("bin"),
        part("index.js"),
        part("lib"),
        part("node_modules"),
        part("package.json"),
    ];
    let roots = shared.now();
    assert_eq!(roots.bind, shown, "{words}");
    assert_eq!(roots.path, [prefix.join("bin"), part("bin")]);
    let secret = part(".npmrc");
    assert!(!roots.bind.iter().any(|bound| secret.starts_with(bound)));
    Ok(())
}

/// A part that is a link, or holds a credential file, is not shown.
#[test]
fn a_part_of_npm_passes_the_same_checks_as_any_folder() -> TestResult {
    let at = at("npm-bad")?;
    let prefix = at.home.join("node");
    let package = prefix.join("lib/node_modules/npm");
    program(&package.join("bin/npm-cli.js"))?;
    std::fs::create_dir_all(package.join("node_modules/dep"))?;
    std::fs::write(package.join("node_modules/dep/.npmrc"), "made")?;
    std::fs::create_dir_all(at.home.join(".ssh"))?;
    std::fs::write(at.home.join(".ssh/id"), "made")?;
    symlink(at.home.join(".ssh/id"), package.join("index.js"))?;
    std::fs::create_dir_all(prefix.join("bin"))?;
    let npm = prefix.join("bin/npm");
    symlink("../lib/node_modules/npm/bin/npm-cli.js", &npm)?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &npm).ok_or("asked")?;
    shared.answer(&words, "Yes");
    assert_eq!(shared.now().bind, [prefix.join("bin"), package.join("bin")]);
    Ok(())
}

#[test]
fn a_box_too_long_for_a_question_cuts_long_folder_names() -> TestResult {
    let at = at("long")?;
    let entry = at.home.join(STORE);
    let inner = "0123456789012345678901234567890123456789";
    let entry = entry.join(inner).join(inner);
    let real = entry.join("bin/gh");
    program(&real)?;
    let link = at.home.join(".local/bin/gh");
    std::fs::create_dir_all(at.home.join(".local/bin"))?;
    symlink(&real, &link)?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &link).ok_or("asked")?;
    assert!(
        words.contains("/012345678901.../012345678901.../012345678901.../bin"),
        "{words}"
    );
    shared.answer(&words, "Yes");
    assert!(shared.now().bind.contains(&entry.join("bin")));
    Ok(())
}
