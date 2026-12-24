//! Whether a configuration Git trusts would still run a program a session
//! can write, from the work tree.
use std::ffi::OsStr;
use std::path::Path;

/// Whether a configuration key names a program Git would run while it
/// reads the work tree or makes a commit.
pub fn names_a_program(key: &str) -> bool {
    let in_section = |section: &str, names: &[&str]| {
        key.starts_with(section)
            && names
                .iter()
                .any(|name| key.rsplit('.').next() == Some(name))
    };
    in_section("filter.", &["clean", "smudge", "process"])
        || in_section("merge.", &["driver"])
        || in_section("diff.", &["command", "textconv", "external"])
        || in_section("gpg.", &["program", "defaultkeycommand"])
}

/// Refuse when the configuration of the work tree at `top`, as `git config
/// --list --show-origin -z` gives it in `fields`, would run a program that
/// a session can write: it would run outside the sandbox. `search` is the
/// `PATH` Git has.
pub fn configured(top: &Path, fields: &[String], search: &OsStr) -> Result<(), String> {
    let writable = |path: &Path| {
        std::fs::canonicalize(path).is_ok_and(|real| {
            real.starts_with(top) && !real.components().any(|part| part.as_os_str() == ".git")
        })
    };
    for pair in fields.chunks(2) {
        let [origin, entry] = pair else { continue };
        if let Some(file) = origin.strip_prefix("file:")
            && writable(&top.join(file))
        {
            return Err(format!(
                "Git reads configuration from {file}, inside the work tree"
            ));
        }
        let Some((key, value)) = entry.split_once('\n') else {
            continue;
        };
        if !names_a_program(key) {
            continue;
        }
        let words = value.split(|c: char| c.is_whitespace() || "\"'=;|&()<>".contains(c));
        for word in words.filter(|word| !word.is_empty()) {
            let on_path = || {
                std::env::split_paths(search)
                    .map(|dir| top.join(dir).join(word))
                    .find(|found| found.is_file())
            };
            let found = Some(top.join(word))
                .filter(|path| path.is_file())
                .or_else(|| (!word.contains('/')).then(on_path).flatten());
            if found.is_some_and(|path| writable(&path)) {
                return Err(format!(
                    "`{key}` runs `{word}`, a file inside the work tree"
                ));
            }
        }
    }
    Ok(())
}
