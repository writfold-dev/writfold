//! URL keys: the one spelling of a page's address a seed, an allowlist
//! entry, a record's `locator` and a world file all agree on. Absolute
//! `http` or `https`; lower-case scheme and host; default port and fragment
//! dropped; userinfo refused and never echoed.

/// The key of `raw`, or why it is refused.
pub fn key(raw: &str) -> Result<String, String> {
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("a URL holds no whitespace or control characters".into());
    }
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or("a URL is absolute: http:// or https://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(format!("the scheme {scheme:?} is not http or https"));
    }
    let rest = rest.split('#').next().unwrap_or_default();
    let (authority, tail) = match rest.find(['/', '?']) {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    if authority.contains('@') {
        return Err("a URL carries no credentials".into());
    }
    let (host, port) = host_and_port(authority)?;
    let default = if scheme == "http" { "80" } else { "443" };
    let port = port.filter(|p| *p != default);
    let tail = if tail.is_empty() || tail.starts_with('?') {
        format!("/{tail}")
    } else {
        tail.to_owned()
    };
    let port = port.map(|p| format!(":{p}")).unwrap_or_default();
    Ok(format!(
        "{scheme}://{}{port}{tail}",
        host.to_ascii_lowercase()
    ))
}

fn host_and_port(authority: &str) -> Result<(&str, Option<&str>), String> {
    let (host, port) = match authority.rfind(':') {
        Some(at) if !authority[at..].contains(']') => {
            (&authority[..at], Some(&authority[at + 1..]))
        }
        _ => (authority, None),
    };
    if host.is_empty() || host == "[]" {
        return Err("a URL names a host".into());
    }
    match port {
        Some(p) if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) => {
            Err("the port is not a number".into())
        }
        Some(p) if p.parse::<u16>().is_err() => Err("the port is out of range".into()),
        _ => Ok((host, port)),
    }
}

/// `scheme://host[:port]` of a key.
pub fn origin(key: &str) -> &str {
    let after = key.find("://").map_or(0, |at| at + 3);
    match key[after..].find('/') {
        Some(at) => &key[..after + at],
        None => key,
    }
}

#[cfg(test)]
mod tests {
    use super::{key, origin};

    #[test]
    fn keys_are_one_spelling() {
        let want = Ok("https://example.org/spec/v2?x=1".to_owned());
        assert_eq!(key("HTTPS://Example.ORG:443/spec/v2?x=1#top"), want);
        assert_eq!(key("http://a.test:80"), Ok("http://a.test/".to_owned()));
        assert_eq!(
            key("http://a.test:8080/p"),
            Ok("http://a.test:8080/p".to_owned())
        );
        assert_eq!(key("https://a.test?q"), Ok("https://a.test/?q".to_owned()));
        assert_eq!(
            key(&key("HTTP://A.test/x").unwrap_or_default()),
            key("http://a.test/x")
        );
    }

    #[test]
    fn refusals_never_echo_credentials() {
        for bad in [
            "ftp://a.test/",
            "a.test/x",
            "https://user:secret@a.test/",
            "https://a.test:port/",
            "https://a.test:99999/",
            "https:///x",
            "https://a b.test/",
        ] {
            let why = key(bad).err().unwrap_or_default();
            assert!(!why.is_empty(), "{bad}");
            assert!(!why.contains("secret"), "{why}");
        }
    }

    #[test]
    fn an_origin_is_scheme_and_authority() {
        assert_eq!(origin("https://a.test:8080/p/q"), "https://a.test:8080");
        assert_eq!(origin("https://a.test"), "https://a.test");
    }
}
