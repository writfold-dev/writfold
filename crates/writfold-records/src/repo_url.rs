//! The key of a repository's URL (#1673): two URLs name one repository
//! exactly when they have one key. This is the one place that says so: a
//! declared repository, an attached store, a cited repository's remote and
//! the policy identity all ask it.
//!
//! - The scheme and the user are dropped, the host is read in lower case, and
//!   the scheme's default port is dropped; another port is kept.
//! - A trailing `/` and `.git` are dropped.
//! - The path of a network URL is compared without case. The path of a local
//!   path or a `file://` URL is kept as written.
//! - A URL with no path has no key.
//!
//! `user@host:path` is Git's short form of an `ssh` URL. Without a scheme,
//! `host.name/path` and `host.name:2222/path`, the form a key is written in,
//! are read as a network URL; any other text is a local path.

/// `text` without the `.git` it ends in: the name a repository goes by.
pub fn without_git(text: &str) -> &str {
    text.trim_end_matches(".git")
}

/// Whether `a` and `b` name one repository.
pub fn same(a: &str, b: &str) -> bool {
    key(a).is_some_and(|a| key(b) == Some(a))
}

/// The key of `url`, or `None` when it names no repository.
pub fn key(url: &str) -> Option<String> {
    let url = url.trim();
    if let Some((scheme, rest)) = url.split_once("://") {
        let scheme = scheme.to_ascii_lowercase();
        if scheme == "file" {
            let under = rest.strip_prefix("localhost");
            return local(under.filter(|p| p.starts_with('/')).unwrap_or(rest));
        }
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        return network(authority, default_port(&scheme), path);
    }
    match url.split_once(':') {
        Some((host, path)) if !host.contains('/') => {
            let ported = path
                .split_once('/')
                .filter(|(port, _)| !host.contains('@') && named(host) && is_port(port));
            match ported {
                Some((port, path)) => network(&format!("{host}:{port}"), None, path),
                None => network(host, None, path),
            }
        }
        _ => match url.split_once('/') {
            Some((host, path)) if named(host) && !host.starts_with(['.', '~']) => {
                network(host, None, path)
            }
            _ => local(url),
        },
    }
}

/// A host that cannot be taken for a folder or a short name.
fn named(host: &str) -> bool {
    host.contains('.') || host.eq_ignore_ascii_case("localhost")
}

fn is_port(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn default_port(scheme: &str) -> Option<&'static str> {
    match scheme {
        "https" => Some("443"),
        "http" => Some("80"),
        "ssh" | "git+ssh" | "ssh+git" => Some("22"),
        "git" => Some("9418"),
        _ => None,
    }
}

fn network(authority: &str, default: Option<&str>, path: &str) -> Option<String> {
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    // A `:` inside `[…]` is part of an IPv6 address.
    let (host, port) = match host.rsplit_once(':') {
        Some((name, port)) if !port.contains(']') => (name, Some(port)),
        _ => (host, None),
    };
    let mut key = host.to_ascii_lowercase();
    if let Some(port) = port.filter(|p| !p.is_empty() && Some(*p) != default) {
        key.push(':');
        key.push_str(port);
    }
    let path = path.trim_start_matches('/').to_ascii_lowercase();
    let path = tidy(&path);
    (!host.is_empty() && !path.is_empty()).then(|| format!("{key}/{path}"))
}

fn local(path: &str) -> Option<String> {
    let path = tidy(path);
    (!path.is_empty()).then(|| path.to_owned())
}

/// `path` without the `/` and `.git` at its end.
fn tidy(mut path: &str) -> &str {
    loop {
        let trimmed = path.trim_end_matches('/');
        let trimmed = trimmed.strip_suffix(".git").unwrap_or(trimmed);
        if trimmed == path {
            return path;
        }
        path = trimmed;
    }
}
