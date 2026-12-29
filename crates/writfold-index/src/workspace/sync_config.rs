//! User push-consent config (`~/.config/writfold/config.toml`) and
//! zero-Git-spawn fast upstream/ref inspection (#1779).
use crate::error::{KbError, Result};
use crate::workspace::{Repo, Workspace};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::thread::ThreadId;
use writfold_runtime::fs::{Keep, replace};

static CONFIG_OVERRIDE: LazyLock<Mutex<HashMap<ThreadId, PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Run `f` with a per-thread override for the user config directory (for
/// isolated tests without mutating process env or `$HOME`).
pub fn with_config_dir<T>(dir: &Path, f: impl FnOnce() -> T) -> T {
    let tid = std::thread::current().id();
    let prev = CONFIG_OVERRIDE
        .lock()
        .ok()
        .and_then(|mut m| m.insert(tid, dir.to_path_buf()));
    let res = f();
    if let Ok(mut m) = CONFIG_OVERRIDE.lock() {
        match prev {
            Some(old) => {
                m.insert(tid, old);
            }
            None => {
                m.remove(&tid);
            }
        }
    }
    res
}

/// Path to the user's Writfold config file outside every KB:
/// `$XDG_CONFIG_HOME/writfold/config.toml` (when absolute), else
/// `$HOME/.config/writfold/config.toml`.
pub fn user_config_path() -> Option<PathBuf> {
    let tid = std::thread::current().id();
    if let Some(dir) = CONFIG_OVERRIDE
        .lock()
        .ok()
        .and_then(|m| m.get(&tid).cloned())
    {
        return Some(dir.join("writfold").join("config.toml"));
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|h| h.join(".config"))
        })?;
    Some(base.join("writfold").join("config.toml"))
}

/// Parsed `(url, branch)` entries from `[push] allow = [...]` in user config.
pub fn read_push_allow() -> Vec<(String, String)> {
    let Some(path) = user_config_path() else {
        return Vec::new();
    };
    let Ok(text) = crate::files::text(&path) else {
        return Vec::new();
    };
    parse_push_allow(&text)
}

/// Parse `[push]` `allow = ["<url> <branch>", ...]` from TOML text.
pub fn parse_push_allow(text: &str) -> Vec<(String, String)> {
    let mut in_push = false;
    let mut raw_list = String::new();
    let mut collecting = false;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_push = line == "[push]";
            collecting = false;
            continue;
        }
        if !in_push {
            continue;
        }
        if !collecting {
            if let Some(rest) = line.strip_prefix("allow")
                && let Some(rhs) = rest.trim_start().strip_prefix('=')
            {
                let rhs = rhs.trim();
                raw_list.push_str(rhs);
                collecting = !rhs.contains(']');
            }
        } else {
            raw_list.push(' ');
            raw_list.push_str(line);
            if line.contains(']') {
                collecting = false;
            }
        }
    }
    extract_quoted_pairs(&raw_list)
}

fn extract_quoted_pairs(raw: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut s = String::new();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                if let Some(esc) = chars.next() {
                    s.push(esc);
                }
            } else if ch == '"' {
                break;
            } else {
                s.push(ch);
            }
        }
        let trimmed = s.trim();
        if let Some((url, branch)) = trimmed.rsplit_once(' ') {
            let (u, b) = (url.trim(), branch.trim());
            if !u.is_empty() && !b.is_empty() {
                entries.push((u.to_owned(), b.to_owned()));
            }
        }
    }
    entries
}

/// Whether `(url, branch)` is explicitly allowed by the user's `[push] allow`.
pub fn is_allowed(url: &str, branch: &str) -> bool {
    read_push_allow()
        .iter()
        .any(|(u, b)| u == url && b == branch)
}

/// Find the allowed branch (if any) for `url` in `[push] allow`.
pub fn allowed_branch_for(url: &str) -> Option<String> {
    read_push_allow()
        .into_iter()
        .find(|(u, _)| u == url)
        .map(|(_, b)| b)
}

/// Atomically add `"<url> <branch>"` to `[push] allow` in user config.
pub fn write_push_allow(url: &str, branch: &str) -> Result<PathBuf> {
    let path = user_config_path().ok_or_else(|| {
        KbError::Refused("cannot find user config directory: set HOME or XDG_CONFIG_HOME".into())
    })?;
    let mut list = read_push_allow();
    let pair = (url.to_owned(), branch.to_owned());
    if !list.contains(&pair) {
        list.push(pair);
    }
    let existing = crate::files::text(&path).unwrap_or_default();
    let updated = update_push_section(&existing, &list);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    replace(&path, updated.as_bytes(), Keep::Durable)?;
    Ok(path)
}

fn update_push_section(existing: &str, entries: &[(String, String)]) -> String {
    let mut kept = Vec::new();
    let mut in_push = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_push = trimmed == "[push]";
            if in_push {
                continue;
            }
        }
        if !in_push {
            kept.push(line);
        }
    }
    let mut out = kept.join("\n");
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
    let items: Vec<String> = entries
        .iter()
        .map(|(u, b)| format!("\"{} {}\"", escape_toml(u), escape_toml(b)))
        .collect();
    out.push_str(&format!("[push]\nallow = [{}]\n", items.join(", ")));
    out
}

fn escape_toml(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Pure file-read snapshot of Git's current branch, upstream config, and refs
/// (zero Git subprocess spawns).
#[derive(Clone, Debug)]
pub struct GitUpstreamFast {
    pub branch: String,
    pub head_oid: Option<String>,
    pub remote: String,
    pub remote_branch: String,
    pub fetch_url: String,
    pub push_url: String,
    pub tracking_oid: Option<String>,
    pub pushed_oid: Option<String>,
}

impl GitUpstreamFast {
    /// Last seen remote tip: tracking ref when push/fetch addresses match,
    /// else Writfold's own `refs/writfold/pushed/...` ref.
    pub fn known_oid(&self) -> Option<&str> {
        if self.fetch_url == self.push_url {
            self.tracking_oid.as_deref().or(self.pushed_oid.as_deref())
        } else {
            self.pushed_oid.as_deref()
        }
    }
}

/// Writfold's own last-pushed ref name for `(remote, branch)`.
pub fn pushed_ref(remote: &str, remote_branch: &str) -> String {
    format!("refs/writfold/pushed/{remote}/{remote_branch}")
}

/// Read current branch, upstream, and relevant ref OIDs from `.git/` files
/// directly via [`writfold_runtime::gitconfig`] (no Git subprocess).
pub fn read_git_upstream_fast(repo: &Repo) -> Option<GitUpstreamFast> {
    let head = crate::files::text(repo.git_dir.join("HEAD")).ok()?;
    let branch = head.trim().strip_prefix("ref: refs/heads/")?.to_owned();
    let cfg_text = crate::files::text(writfold_runtime::gitconfig::file(&repo.git_dir)).ok()?;
    let cfg = writfold_runtime::gitconfig::read(&cfg_text);
    let get = |sec: &str, sub: &str, key: &str| -> Option<String> {
        cfg.variables()
            .filter(|(s, k, _)| s.name == sec && s.sub.as_deref() == Some(sub) && *k == key)
            .filter_map(|(_, _, v)| v)
            .last()
            .map(str::to_owned)
    };
    let remote = get("branch", &branch, "remote")
        .or_else(|| cfg.remotes().into_iter().next().map(|(name, _)| name))?;
    let remote_branch = get("branch", &branch, "merge")
        .map(|m| m.strip_prefix("refs/heads/").unwrap_or(&m).to_owned())
        .unwrap_or_else(|| branch.clone());
    let fetch_url = get("remote", &remote, "url")?;
    let push_url = get("remote", &remote, "pushurl").unwrap_or_else(|| fetch_url.clone());
    let head_oid = resolve_ref(&repo.git_dir, &format!("refs/heads/{branch}"));
    let tracking_oid = resolve_ref(
        &repo.git_dir,
        &format!("refs/remotes/{remote}/{remote_branch}"),
    );
    let pushed_oid = resolve_ref(&repo.git_dir, &pushed_ref(&remote, &remote_branch));
    Some(GitUpstreamFast {
        branch,
        head_oid,
        remote,
        remote_branch,
        fetch_url,
        push_url,
        tracking_oid,
        pushed_oid,
    })
}

/// Resolve a Git ref directly from `.git/<ref>` or `.git/packed-refs`.
pub fn resolve_ref(git_dir: &Path, refname: &str) -> Option<String> {
    if let Ok(text) = crate::files::text(git_dir.join(refname)) {
        let trimmed = text.trim();
        if let Some(target) = trimmed.strip_prefix("ref: ") {
            return resolve_ref(git_dir, target.trim());
        }
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    let packed = crate::files::text(git_dir.join("packed-refs")).ok()?;
    for line in packed.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('^') {
            continue;
        }
        if let Some((oid, name)) = line.split_once(' ')
            && name.trim() == refname
        {
            return Some(oid.trim().to_owned());
        }
    }
    None
}

/// Fast (zero-Git-spawn) view of automatic push configuration and branch state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FastOwed {
    /// KB does not request `push = "after-write"` (or not a standalone KB repo).
    Disabled,
    /// KB requests `push = "after-write"` but user config has no matching allow.
    Off {
        url: Option<String>,
        branch: Option<String>,
    },
    /// User config allows `(url, allowed_branch)`, but checkout is on `branch`.
    WrongBranch {
        branch: String,
        allowed_branch: String,
        head_differs: bool,
    },
    /// User config allows `(url, remote_branch)` for the current branch.
    Allowed {
        remote: String,
        branch: String,
        url: String,
        head_differs: bool,
    },
}

/// Whether `.writfold/kb.toml` sets `push = "after-write"` (pure file read).
pub fn kb_wants_after_write(root: &Path) -> bool {
    let Ok(text) = crate::files::text(root.join(super::SETTING)) else {
        return false;
    };
    text.lines().any(|line| {
        let l = line.split('#').next().unwrap_or("").trim();
        l.starts_with("push")
            && l.split_once('=').is_some_and(|(k, v)| {
                k.trim() == "push" && v.trim().trim_matches('"') == "after-write"
            })
    })
}

/// Fast zero-spawn inspection of whether automatic push is off, on another
/// branch, or allowed (and whether `HEAD` differs from last-seen remote ref).
pub fn fast_owed(ws: &Workspace) -> FastOwed {
    let Some(repo) = &ws.repo else {
        return FastOwed::Disabled;
    };
    if !repo.prefix.is_empty() || !kb_wants_after_write(&ws.root) {
        return FastOwed::Disabled;
    }
    let Some(up) = read_git_upstream_fast(repo) else {
        return FastOwed::Off {
            url: None,
            branch: None,
        };
    };
    let allow = read_push_allow();
    if allow
        .iter()
        .any(|(u, b)| u == &up.push_url && b == &up.remote_branch)
    {
        let head_differs = up.head_oid.is_some() && up.head_oid.as_deref() != up.known_oid();
        return FastOwed::Allowed {
            remote: up.remote,
            branch: up.remote_branch,
            url: up.push_url,
            head_differs,
        };
    }
    if let Some((_, allowed_branch)) = allow.iter().find(|(u, _)| u == &up.fetch_url)
        && allowed_branch != &up.branch
    {
        let base_oid = resolve_ref(
            &repo.git_dir,
            &format!("refs/remotes/{}/{allowed_branch}", up.remote),
        )
        .or_else(|| resolve_ref(&repo.git_dir, &format!("refs/heads/{allowed_branch}")));
        let head_differs = up.head_oid.is_some() && up.head_oid != base_oid;
        return FastOwed::WrongBranch {
            branch: up.branch,
            allowed_branch: allowed_branch.clone(),
            head_differs,
        };
    }
    FastOwed::Off {
        url: Some(up.fetch_url),
        branch: Some(up.remote_branch),
    }
}
