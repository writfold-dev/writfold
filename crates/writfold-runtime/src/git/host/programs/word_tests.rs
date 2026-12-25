use super::configured;
use crate::testdir::Dir;

/// A tree with files whose names are words of ordinary filter values.
fn tree(name: &str, files: &[&str]) -> std::io::Result<(Dir, std::path::PathBuf)> {
    let dir = Dir::new(name)?;
    let top = std::fs::canonicalize(&dir)?;
    for file in files {
        std::fs::write(top.join(file), "")?;
    }
    Ok((dir, top))
}

fn refused(top: &std::path::Path, key: &str, value: &str, search: &str) -> bool {
    let fields = ["command line:".to_owned(), format!("{key}\n{value}")];
    configured(top, &fields, search.as_ref()).is_err()
}

#[test]
fn a_word_that_is_no_program_and_no_path_names_no_file() -> std::io::Result<()> {
    let names = [
        "clean",
        "smudge",
        "filter-process",
        "git-lfs",
        "run",
        "f.sh",
        "r",
    ];
    let (_dir, top) = tree("words", &names)?;
    let refused = |value: &str| refused(&top, "filter.a.clean", value, "");
    for (key, value) in super::LFS {
        assert!(!self::refused(&top, key, value, ""), "{key}");
    }
    assert!(!refused("mytool clean -- %f"));
    for value in [
        "./run",
        "run --fast",
        "A=1 run",
        "true; run",
        "sh run",
        "python3 -u r",
        "tool f.sh",
        "tool --with=./r",
        "git-lfs clean -- %f ; run",
        "env A=1 nice -n 5 ./run",
        "sh -c './run %f'",
        "bash -ec \"cat | ./run\"",
        "python3 -c 'open(\"./r\")' x",
        "\"./run\" --fast",
    ] {
        assert!(refused(value), "{value}");
    }
    Ok(())
}

/// The values that git-crypt, Git LFS, nbstripout from a virtualenv in the
/// tree, husky and pre-commit write, beside files with the names of their
/// arguments.
#[test]
fn the_usual_tools_are_not_refused() -> std::io::Result<()> {
    let names = ["clean", "smudge", "diff", "format", "nbstripout", "x"];
    let (_dir, top) = tree("usual", &names)?;
    // As `python -m venv` makes it: a link to the system's interpreter.
    std::fs::create_dir_all(top.join(".venv/bin"))?;
    let python = top.join(".venv/bin/python3");
    std::os::unix::fs::symlink("/bin/sh", &python)?;
    let python = python.display();
    let venv = [
        format!("\"{python}\" -m nbstripout"),
        format!("\"{python}\" -m nbstripout -t"),
    ];
    let mut values = vec![
        ("filter.nbstripout.clean", venv[0].as_str()),
        ("filter.nbstripout.smudge", "cat"),
        ("diff.ipynb.textconv", venv[1].as_str()),
        ("filter.git-crypt.smudge", "\"git-crypt\" smudge"),
        ("filter.git-crypt.clean", "\"git-crypt\" clean"),
        ("diff.git-crypt.textconv", "\"git-crypt\" diff"),
        ("filter.lfs.smudge", "git-lfs smudge --skip -- %f"),
        ("filter.lfs.process", "git-lfs filter-process --skip"),
        ("filter.f.clean", "sh -c 'format -x | cat'"),
        ("filter.f.clean", "python3 -c 'import x'"),
        ("core.hookspath", ".husky/_"),
    ];
    values.extend(super::LFS);
    for (key, value) in values {
        let search = "/usr/bin:/bin";
        assert!(!refused(&top, key, value, search), "{key} {value}");
    }
    Ok(())
}
