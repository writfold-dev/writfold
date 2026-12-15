//! The optional binding needs a complete declaration and remote inventory.
//! Do not change how ordinary judgments locate or name the subject.
mod remote;

use super::super::{receipt, subject::Subject};
use crate::declared;
use std::fs;
use std::path::Path;
use writfold_core::exit_capture::Candidate;

pub(crate) struct Inventory {
    pub(super) keys: Vec<String>,
    pub(super) candidates: Vec<Candidate>,
}

impl Inventory {
    pub(crate) fn read(root: &Path, subject: &Subject) -> Option<Self> {
        let paths = declarations(root, declared::DIR)?;
        if paths.is_empty() {
            return None;
        }
        // declared::read also checks name clashes with attached stores.
        declarations(root, crate::store::DIR)?;
        let all = declared::read(root).ok()?;
        if all.len() != paths.len() || all.iter().any(|d| paths.binary_search(&d.path).is_err()) {
            return None;
        }
        let urls = remote_urls(&subject.git_dir)?;
        let mut keys = Vec::new();
        let mut candidates = Vec::new();
        for d in all {
            // Match literally before checking the spelling. Filtering out a
            // local match could hide a competing declaration from the kernel.
            let named = d.names(&subject.name);
            let primary = urls.contains(&d.url);
            let mut mirror = false;
            for url in d.mirrors.iter().filter(|url| urls.contains(url)) {
                remote::nonlocal(url).then_some(())?;
                mirror = true;
            }
            if (named || primary || mirror) && !remote::nonlocal(&d.url) {
                return None;
            }
            let tagged = serde_json::json!(["repository", d.name, d.url]);
            let digest = receipt::sha(receipt::canonical(&tagged).as_bytes());
            candidates.push(Candidate {
                named,
                primary,
                mirror,
                key: keys.len(),
            });
            keys.push(digest);
        }
        Some(Self { keys, candidates })
    }
}

fn directory(path: &Path) -> bool {
    path.ancestors()
        .all(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()))
}

pub(super) fn regular(path: &Path) -> bool {
    path.parent().is_some_and(directory) && fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// The ordinary declaration reader tolerates a partial directory listing.
/// Check the exact names, not just the count, before supplying candidates.
fn declarations(root: &Path, dir: &str) -> Option<Vec<String>> {
    let base = root.join(dir);
    if !base.try_exists().ok()? && !base.is_symlink() {
        return Some(Vec::new());
    }
    directory(&base).then_some(())?;
    let mut names = Vec::new();
    for entry in fs::read_dir(base).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        if !name.ends_with(".toml") || (dir == declared::DIR && name.starts_with('.')) {
            continue;
        }
        entry.file_type().ok()?.is_file().then_some(())?;
        names.push(format!("{dir}/{name}"));
    }
    names.sort();
    Some(names)
}

fn remote_urls(git_dir: &Path) -> Option<Vec<String>> {
    let link = git_dir.join("commondir");
    let common = match fs::symlink_metadata(&link) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => git_dir.to_owned(),
        Ok(_) if regular(&link) => git_dir.join(fs::read_to_string(link).ok()?.trim()),
        _ => return None,
    };
    let path = common.join("config");
    regular(&path).then_some(())?;
    literal_urls(&fs::read_to_string(path).ok()?)
}

/// `remotes` takes the first URL per remote. Withhold the optional key if
/// there are more, or the clone uses includes, rewrites or nonliteral URLs.
fn literal_urls(config: &str) -> Option<Vec<String>> {
    let mut count = 0;
    let mut remote = false;
    for line in config.lines().map(str::trim) {
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if line.ends_with('\\') {
            return None;
        }
        if let Some(header) = line.strip_prefix('[') {
            let header = header.strip_suffix(']')?.trim();
            let section = header.split([' ', '\t', '.']).next()?.to_ascii_lowercase();
            if matches!(section.as_str(), "include" | "includeif" | "url") {
                return None;
            }
            remote = section == "remote";
            if remote {
                let name = header
                    .strip_prefix("remote")?
                    .trim()
                    .strip_prefix('"')?
                    .strip_suffix('"')?;
                if name.is_empty() || name.contains(['"', '\\']) {
                    return None;
                }
            }
            continue;
        }
        let (key, value) = line.split_once('=').unwrap_or((line, ""));
        if key.trim().eq_ignore_ascii_case("worktreeconfig") {
            return None;
        }
        if key.trim().eq_ignore_ascii_case("url") {
            let raw = value.trim();
            let url = raw
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(raw);
            if !remote || url.is_empty() || url.contains(['"', '\\', '#', ';']) {
                return None;
            }
            count += 1;
        }
    }
    let urls: Vec<_> = crate::stale::target::remotes(config)
        .into_iter()
        .filter_map(|(_, url)| url)
        .collect();
    (urls.len() == count).then_some(urls)
}
