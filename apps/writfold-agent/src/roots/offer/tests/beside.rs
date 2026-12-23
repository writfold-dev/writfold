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
        "gh is installed at ~/.local/bin, a link into ~/.local/share/store/012345678901.../bin; it loads from ~/.local/share/store/012345678901.../lib beside it. Show these folders read-only in this project, until you remove them?"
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
    super::super::keep(&at.home, &at.tree, &[at.home.join(".local/bin"), bin])?;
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
