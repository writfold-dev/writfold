//! URL keys: the one spelling of a page's address a seed, an allowlist
//! entry, a record's `locator`, an owed list and a world file all agree on.
//! Absolute `http` or `https`; lower-case scheme and host; default port and
//! fragment dropped; userinfo refused and never echoed.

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
#[tauten::pure]
#[tauten::ensures(result.len() <= key.len())]
pub fn origin(key: &str) -> &str {
    let after = key.find("://").map_or(0, |at| at + 3);
    match key[after..].find('/') {
        Some(at) => &key[..after + at],
        None => key,
    }
}

/// Split a canonical origin (`scheme://host[:port]`) into `(scheme, host, port)`
/// with default ports (`80` for `http`, `443` for `https`) resolved for
/// [`tauten::cap::HttpEndpoint`].
#[tauten::pure]
pub fn parse_origin(origin: &str) -> Option<(&str, &str, u16)> {
    let (scheme, authority) = origin.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let default_port = if scheme == "https" { 443 } else { 80 };
    let (host, port) = match authority.rfind(':') {
        Some(at) if !authority[at..].contains(']') => {
            let port = authority[at + 1..].parse::<u16>().ok()?;
            (&authority[..at], port)
        }
        _ => (authority, default_port),
    };
    (!host.is_empty()).then_some((scheme, host, port))
}

/// Whether `raw` has a `scheme://authority` whose authority holds userinfo (`@`).
pub fn has_userinfo(raw: &str) -> bool {
    let Some((_, rest)) = raw.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    authority.contains('@')
}

/// The key a `Location` header names, resolved against the page it came
/// from; refused (never echoed) when it is not an acceptable URL.
pub fn join(base: &str, location: &str) -> Result<String, String> {
    let location = location.trim();
    if location.contains("://") {
        return key(location);
    }
    let scheme = base.split("://").next().unwrap_or_default();
    let origin = origin(base);
    if let Some(rest) = location.strip_prefix("//") {
        return key(&format!("{scheme}://{rest}"));
    }
    if location.starts_with('/') {
        return key(&format!("{origin}{}", dots(location)));
    }
    let path = base[origin.len()..].split('?').next().unwrap_or("/");
    if location.starts_with('?') {
        return key(&format!("{origin}{path}{location}"));
    }
    let dir = &path[..path.rfind('/').map_or(0, |at| at + 1)];
    key(&format!("{origin}{}", dots(&format!("{dir}{location}"))))
}

/// A path without `.` and `..` segments; the query stays as written.
fn dots(path_query: &str) -> String {
    let (path, query) = match path_query.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path_query, None),
    };
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/').skip(1) {
        match part {
            "." => {}
            ".." => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    let mut joined = format!("/{}", out.join("/"));
    if (path.ends_with("/.") || path.ends_with("/..")) && !joined.ends_with('/') {
        joined.push('/');
    }
    match query {
        Some(q) => format!("{joined}?{q}"),
        None => joined,
    }
}

#[cfg(test)]
mod tests {
    use super::{has_userinfo, join, key, origin};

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
        assert!(has_userinfo("https://user:secret@a.test/x"));
        assert!(has_userinfo("custom://tok@host/path"));
        assert!(!has_userinfo("https://a.test/path?email=a@b"));
        assert!(!has_userinfo("TCK-12"));
    }

    #[test]
    fn an_origin_is_scheme_and_authority() {
        assert_eq!(origin("https://a.test:8080/p/q"), "https://a.test:8080");
        assert_eq!(origin("https://a.test"), "https://a.test");
        assert_eq!(
            super::parse_origin("https://a.test"),
            Some(("https", "a.test", 443))
        );
        assert_eq!(
            super::parse_origin("http://127.0.0.1:8080"),
            Some(("http", "127.0.0.1", 8080))
        );
        assert_eq!(
            super::parse_origin("http://[::1]:8080"),
            Some(("http", "[::1]", 8080))
        );
    }

    #[test]
    fn a_location_is_resolved_against_its_page() {
        let base = "https://a.test/docs/spec/v2?x=1";
        let want = |p: &str| Ok(format!("https://a.test{p}"));
        assert_eq!(join(base, "/other"), want("/other"));
        assert_eq!(join(base, "v3"), want("/docs/spec/v3"));
        assert_eq!(join(base, "../v3?y=2"), want("/docs/v3?y=2"));
        assert_eq!(join(base, "./a/../b"), want("/docs/spec/b"));
        assert_eq!(join(base, "?z=3"), want("/docs/spec/v2?z=3"));
        assert_eq!(join(base, "//b.test/p"), Ok("https://b.test/p".to_owned()));
        assert_eq!(
            join(base, "HTTP://B.test:80/p#f"),
            Ok("http://b.test/p".to_owned())
        );
    }

    #[test]
    fn a_location_with_credentials_or_another_scheme_is_refused_unechoed() {
        for bad in [
            "https://me:secret@a.test/x",
            "//me:secret@a.test/x",
            "ftp://a.test/x",
            "javascript://secret/x",
        ] {
            let why = join("https://a.test/p", bad).err().unwrap_or_default();
            assert!(!why.is_empty() && !why.contains("secret"), "{bad}: {why}");
        }
    }
}
