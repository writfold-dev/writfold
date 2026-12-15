//! A conservative subset of Git remote spellings, not a host lookup or a
//! normalization rule. The key and matches still use the original bytes.

pub(super) fn nonlocal(url: &str) -> bool {
    if let Some((scheme, rest)) = url.split_once("://") {
        let Some((authority, path)) = rest.split_once('/') else {
            return false;
        };
        let host = match authority.split_once(':') {
            None => authority,
            Some((host, port)) if valid_port(port) => host,
            _ => return false,
        };
        matches!(scheme, "https" | "ssh" | "git")
            && valid_host(host, scheme == "ssh")
            && valid_path(path)
    } else {
        // Require user@host or a dotted host in scp syntax. A bare prefix
        // could instead be a drive letter, file: or an unsupported scheme.
        let Some((host, path)) = url.split_once(':') else {
            return false;
        };
        host.contains(['@', '.']) && valid_host(host, true) && valid_path(path)
    }
}

fn valid_port(port: &str) -> bool {
    port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p != 0)
}

fn valid_host(host: &str, ssh: bool) -> bool {
    let name = match host.split_once('@') {
        None => host,
        Some((user, name)) if ssh && component(user) && !user.starts_with('-') => name,
        _ => return false,
    };
    name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn valid_path(path: &str) -> bool {
    path.strip_suffix('/')
        .unwrap_or(path)
        .split('/')
        .all(component)
}

fn component(s: &str) -> bool {
    !matches!(s, "" | "." | "..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::nonlocal;

    #[test]
    fn network_urls_and_scp_paths() {
        for url in [
            "https://example.invalid/org/repo.git",
            "ssh://git@example.invalid:2222/org/repo",
            "git://example.invalid/repo/",
            "git@server:org/repo.git",
            "example.invalid:org/repo.git",
        ] {
            assert!(nonlocal(url), "{url}");
        }
    }

    #[test]
    fn local_or_ambiguous_spellings() {
        for url in [
            "/tmp/repo.git",
            "//server/share/repo.git",
            "../repo.git",
            "./example.invalid:repo.git",
            "repos/git@example.invalid:repo.git",
            "repo.git",
            "C:/repo.git",
            r"C:\repo.git",
            "c:repo.git",
            "file:///tmp/repo.git",
            "file:/tmp/repo.git",
            "file:repo.git",
            "ext::helper",
            "ftp://example.invalid/repo.git",
            "https:example.invalid/repo.git",
            "https:///repo.git",
            "https://example.invalid/",
            "https://user:secret@example.invalid/repo.git",
            "ssh://git@:22/repo.git",
            "ssh://host:65536/repo.git",
            "git://host/../repo.git",
            "git@host:",
            "git@@host:repo.git",
            "example.invalid::repo.git",
        ] {
            assert!(!nonlocal(url), "{url}");
        }
    }
}
