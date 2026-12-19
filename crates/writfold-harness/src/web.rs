//! The origin of a web call's URL (#677): `scheme://host[:port]`, lower
//! case, the scheme's default port dropped. Only `http` and `https`; a URL
//! with userinfo, whitespace, no host or a bad port has no origin. This is
//! the one spelling an allowlist entry, an approval and a fetch agree on.
//! The fetch crate (`writfold-fetch`) normalises URLs the same way for the
//! network side; the agent tests that the two agree on a corpus.

/// The origin of `url`, or `None` when it is not an acceptable URL.
pub fn origin_of(url: &str) -> Option<String> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let default = match scheme.as_str() {
        "http" => "80",
        "https" => "443",
        _ => return None,
    };
    let rest = rest.split('#').next().unwrap_or_default();
    let authority = match rest.find(['/', '?']) {
        Some(at) => &rest[..at],
        None => rest,
    };
    if authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rfind(':') {
        Some(at) if !authority[at..].contains(']') => {
            (&authority[..at], Some(&authority[at + 1..]))
        }
        _ => (authority, None),
    };
    if host.is_empty() || host == "[]" {
        return None;
    }
    let port = match port {
        Some(p) if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) => return None,
        Some(p) if p.parse::<u16>().is_err() => return None,
        Some(p) if p != default => format!(":{p}"),
        _ => String::new(),
    };
    Some(format!("{scheme}://{}{port}", host.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::origin_of;

    #[test]
    fn an_origin_is_the_scheme_host_and_a_non_default_port() {
        let of = |url: &str| origin_of(url).unwrap_or_default();
        assert_eq!(
            of("HTTPS://Example.ORG/a/b?q=1#frag"),
            "https://example.org"
        );
        assert_eq!(of("http://example.org:80/x"), "http://example.org");
        assert_eq!(of("https://example.org:8443"), "https://example.org:8443");
        assert_eq!(of("https://example.org?x=1"), "https://example.org");
    }

    #[test]
    fn a_url_that_is_not_plain_has_no_origin() {
        for url in [
            "ftp://example.org/x",
            "example.org/x",
            "https://user:pw@example.org/",
            "https:///x",
            "https://example.org:80a/",
            "https://example.org:99999/",
            "https://exa mple.org/",
            "",
        ] {
            assert_eq!(origin_of(url), None, "{url:?}");
        }
    }
}
