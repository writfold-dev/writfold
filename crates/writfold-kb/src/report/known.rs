//! What this machine knows to be private, read from the KB's index and from
//! Git's own files: no program is run.
use super::redact::Known;
use crate::error::Result;
use crate::session::Session;
use crate::stale::repos::common_dir;
use crate::stale::target::remotes;
use crate::workspace::find_repo;
use std::path::Path;

/// Names that are nobody's secret, however a project uses them.
const PUBLIC: [&str; 4] = ["writfold", "main", "master", "HEAD"];

/// The record IDs, aliases, asset names, projects and the current run of the
/// KB; then the folder, branches, remotes and Git identity of the KB's
/// repository and of the one the caller stands in.
pub(super) fn gather(session: &Session<'_>, cwd: &Path, home: Option<&str>) -> Result<Known> {
    let mut known = Known::default();
    for query in [
        "SELECT id FROM records",
        "SELECT alias FROM aliases",
        "SELECT title FROM records WHERE kind = 'asset' AND title IS NOT NULL",
        "SELECT project FROM records WHERE project IS NOT NULL",
    ] {
        let mut statement = session.conn.prepare(query)?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            known.records.push(row?);
        }
    }
    known.records.extend(crate::runs::current_in(session.ws));
    for dir in [session.ws.root.as_path(), cwd] {
        repository(dir, home, &mut known)?;
    }
    for config in [".gitconfig", ".config/git/config"] {
        if let Some(home) = home {
            identity(&Path::new(home).join(config), Some(home), &mut known, 0);
        }
    }
    for list in [&mut known.records, &mut known.branches, &mut known.remotes] {
        list.retain(|n| !PUBLIC.contains(&n.as_str()));
        list.sort();
        list.dedup();
    }
    Ok(known)
}

/// The folder, branches, remotes and identity of the repository holding `dir`;
/// nothing where it is in none.
fn repository(dir: &Path, home: Option<&str>, known: &mut Known) -> Result<()> {
    let Some(repo) = find_repo(dir)? else {
        return Ok(());
    };
    // A project's folder is mostly its name; a short one (`kb`, `app`) is a
    // word a report needs.
    let folder = repo.work_tree.file_name().and_then(|n| n.to_str());
    let folder = folder.filter(|n| n.chars().count() >= 5);
    known.records.extend(folder.map(str::to_owned));
    let common = common_dir(&repo.git_dir);
    let config = common.join("config");
    identity(&config, home, known, 0);
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    for (name, url) in remotes(&text) {
        known.remotes.push(name);
        known.remotes.extend(url);
    }
    let heads = common.join("refs").join("heads");
    loose(&heads, "", &mut known.branches);
    let packed = std::fs::read_to_string(common.join("packed-refs")).unwrap_or_default();
    let heads = packed.lines().filter_map(|l| l.split_once(" refs/heads/"));
    known.branches.extend(heads.map(|h| h.1.to_owned()));
    Ok(())
}

/// The branch names under `dir`, which stands for `prefix`.
fn loose(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        match entry.path().is_dir() {
            true => loose(&entry.path(), &format!("{name}/"), out),
            false => out.push(name),
        }
    }
}

/// How deep one config file may include another.
const INCLUDES: usize = 5;

/// `user.name` and `user.email` of a Git config file and of those it
/// includes. An `includeIf` is followed whatever its condition says: one name
/// too many is redacted, never one too few.
fn identity(file: &Path, home: Option<&str>, known: &mut Known, depth: usize) {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut section = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            let name = header.split([' ', ']', '"']).next().unwrap_or_default();
            section = name.to_ascii_lowercase();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (
            key.trim().to_ascii_lowercase(),
            value.trim().trim_matches('"'),
        );
        match (section.as_str(), key.as_str()) {
            ("user", "name" | "email") => known.names.push(value.to_owned()),
            ("include" | "includeif", "path") if depth < INCLUDES => {
                let under_home = value.strip_prefix("~/").zip(home);
                let next = match under_home {
                    Some((rest, home)) => Path::new(home).join(rest),
                    // A relative path is relative to the including file.
                    None => file.parent().unwrap_or(Path::new(".")).join(value),
                };
                identity(&next, home, known, depth + 1);
            }
            _ => {}
        }
    }
}
