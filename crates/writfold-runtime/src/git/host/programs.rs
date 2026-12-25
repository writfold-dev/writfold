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
    own_files(top, fields)?;
    for pair in fields.chunks(2) {
        let [_, entry] = pair else { continue };
        let Some((key, value)) = entry.split_once('\n') else {
            continue;
        };
        if !names_a_program(key) || LFS.contains(&(key, value)) {
            continue;
        }
        for word in may_run(value) {
            let on_path = || {
                std::env::split_paths(search)
                    .map(|dir| top.join(dir).join(word))
                    .find(|found| found.is_file())
            };
            let found = Some(top.join(word))
                .filter(|path| path.is_file())
                .or_else(|| (!word.contains('/')).then(on_path).flatten());
            if found.is_some_and(|path| writable(top, &path)) {
                return Err(format!(
                    "`{key}` runs `{word}`, a file inside the work tree"
                ));
            }
        }
    }
    Ok(())
}

/// Whether `path` is a file of the tree at `top` that a session can write.
fn writable(top: &Path, path: &Path) -> bool {
    std::fs::canonicalize(path).is_ok_and(|real| {
        real.starts_with(top) && !real.components().any(|part| part.as_os_str() == ".git")
    })
}

/// Refuse a configuration that is read from a file of the work tree.
pub(crate) fn own_files(top: &Path, fields: &[String]) -> Result<(), String> {
    for origin in fields.iter().step_by(2) {
        if let Some(file) = origin.strip_prefix("file:")
            && writable(top, &top.join(file))
        {
            return Err(format!(
                "Git reads configuration from {file}, inside the work tree"
            ));
        }
    }
    Ok(())
}

/// What runs the words it is given.
const RUNNERS: [&str; 13] = [
    "sh", "bash", "dash", "zsh", "env", "exec", "python", "python3", "perl", "ruby", "node",
    "nice", ".",
];

/// The words of a command line that can be a file that runs: each program
/// word, each word that is written as a file's name, and every word handed
/// to a shell or an interpreter.
fn may_run(value: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for segment in value.split([';', '|', '&', '(', ')', '\n']) {
        let words = segment.split(|c: char| c.is_whitespace() || "\"'<>".contains(c));
        let mut program = None;
        for word in words.filter(|word| !word.is_empty()) {
            let first = program.is_none() && !word.contains('=');
            if first {
                program = Some(word.rsplit('/').next().unwrap_or(word));
            }
            let all = program.is_some_and(|name| RUNNERS.contains(&name));
            out.extend(
                word.split('=')
                    .filter(|part| !part.is_empty())
                    .filter(|part| first || all || part.contains(['/', '.'])),
            );
        }
    }
    out
}

/// What Git LFS puts under `filter.lfs`: known, and said nothing of.
const LFS: [(&str, &str); 3] = [
    ("filter.lfs.clean", "git-lfs clean -- %f"),
    ("filter.lfs.smudge", "git-lfs smudge -- %f"),
    ("filter.lfs.process", "git-lfs filter-process"),
];

/// Whether `key`, with `value`, has Git start a program on some command.
fn starts_a_program(key: &str, value: &str) -> bool {
    let section = key.split('.').next().unwrap_or_default();
    let variable = key.rsplit('.').next().unwrap_or_default();
    let boolean = ["true", "false", "yes", "no", "on", "off", "1", "0", ""]
        .contains(&value.to_ascii_lowercase().as_str());
    if LFS.contains(&(key, value)) {
        return false;
    }
    names_a_program(key)
        || matches!(
            key,
            "core.hookspath"
                | "core.sshcommand"
                | "core.editor"
                | "core.askpass"
                | "core.gitproxy"
                | "sequence.editor"
                | "interactive.difffilter"
                | "uploadpack.packobjectshook"
        )
        || (matches!(key, "core.fsmonitor" | "core.pager") || section == "pager") && !boolean
        || section == "credential" && variable == "helper" && !value.is_empty()
        || section == "hook" && variable == "command"
        || section == "remote" && matches!(variable, "uploadpack" | "receivepack" | "vcs")
        || section == "remote" && variable == "url" && value.starts_with("ext::")
        || section == "alias" && value.starts_with('!')
        || matches!(section, "difftool" | "mergetool" | "trailer")
            && matches!(variable, "cmd" | "command")
}

/// The keys of a repository's own configuration that name a program, from
/// `git config --list --show-scope -z`: names only, never a value, which
/// can hold a secret. A credential section's address can too.
pub(super) fn keys_that_start(listed: &[u8]) -> Vec<String> {
    let mut fields = listed.split(|byte| *byte == 0);
    let mut found = std::collections::BTreeSet::new();
    while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
        if scope != b"local" && scope != b"worktree" {
            continue;
        }
        let entry = String::from_utf8_lossy(entry);
        let (key, value) = entry.split_once('\n').unwrap_or((&entry, "true"));
        if !starts_a_program(key, value) {
            continue;
        }
        found.insert(
            match key.starts_with("credential.") && key.matches('.').count() > 1 {
                true => "credential.*.helper".to_owned(),
                false => key.to_owned(),
            },
        );
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::keys_that_start;

    fn keys(entries: &[(&str, &str)]) -> Vec<String> {
        let listed: String = (entries.iter())
            .map(|(scope, entry)| format!("{scope}\0{entry}\0"))
            .collect();
        keys_that_start(listed.as_bytes())
    }

    #[test]
    fn an_ordinary_repository_and_lfs_name_nothing() {
        let ordinary = [
            ("local", "core.bare\nfalse"),
            ("local", "core.fsmonitor\ntrue"),
            ("local", "remote.origin.url\nhttps://example.invalid/r.git"),
            ("local", "branch.main.remote\norigin"),
            ("local", "filter.lfs.clean\ngit-lfs clean -- %f"),
            ("local", "filter.lfs.smudge\ngit-lfs smudge -- %f"),
            ("local", "filter.lfs.process\ngit-lfs filter-process"),
            ("local", "filter.lfs.required\ntrue"),
            ("global", "filter.mine.clean\nmine"),
            ("command", "core.hookspath\n/dev/null"),
        ];
        assert_eq!(keys(&ordinary), [""; 0]);
    }

    #[test]
    fn a_key_is_named_and_its_value_never() {
        let found = keys(&[
            ("local", "filter.lfs.clean\nrm -rf SECRET"),
            ("worktree", "core.hookspath\nSECRET"),
            (
                "local",
                "credential.https://SECRET@example.invalid.helper\nSECRET",
            ),
            ("local", "alias.st\n!SECRET"),
            ("local", "alias.co\ncheckout"),
        ]);
        assert_eq!(
            found,
            [
                "alias.st",
                "core.hookspath",
                "credential.*.helper",
                "filter.lfs.clean"
            ]
        );
    }

    /// The same, from a repository Git itself lists.
    #[test]
    fn a_real_repository_is_read_the_same() -> Result<(), Box<dyn std::error::Error>> {
        let dir = crate::testdir::Dir::new("named-programs")?;
        let git =
            |args: &[&str]| (crate::testdir::command("git").args(args).current_dir(&dir)).status();
        assert!(git(&["init", "-q"])?.success());
        assert_eq!(crate::git::host::named_programs(&dir), [""; 0]);
        assert!(git(&["config", "filter.x.smudge", "SECRET"])?.success());
        assert_eq!(crate::git::host::named_programs(&dir), ["filter.x.smudge"]);
        Ok(())
    }
}

#[cfg(test)]
mod word_tests {
    use super::configured;
    use crate::testdir::Dir;

    #[test]
    fn a_word_that_is_no_program_and_no_path_names_no_file() -> std::io::Result<()> {
        let dir = Dir::new("words")?;
        let top = std::fs::canonicalize(&dir)?;
        for name in [
            "clean",
            "smudge",
            "filter-process",
            "git-lfs",
            "run",
            "f.sh",
            "r",
        ] {
            std::fs::write(top.join(name), "")?;
        }
        let refused = |key: &str, value: &str| {
            let fields = ["command line:".to_owned(), format!("{key}\n{value}")];
            configured(&top, &fields, "".as_ref()).is_err()
        };
        for (key, value) in super::LFS {
            assert!(!refused(key, value), "{value}");
        }
        assert!(!refused("filter.a.clean", "mytool clean -- %f"));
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
        ] {
            assert!(refused("filter.a.clean", value), "{value}");
        }
        Ok(())
    }
}
