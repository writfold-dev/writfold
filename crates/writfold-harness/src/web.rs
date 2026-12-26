//! The origin of a web call's URL (#677): `scheme://host[:port]`, lower
//! case, the scheme's default port dropped. Only `http` and `https`; a URL
//! with userinfo, whitespace, no host or a bad port has no origin. This is
//! the one spelling an allowlist entry, an approval and a fetch agree on.
//! The fetch crate (`writfold-fetch`) normalises URLs the same way for the
//! network side; the agent tests that the two agree on a corpus.

use std::net::{Ipv4Addr, Ipv6Addr};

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
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    if authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port)),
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

/// Whether an origin is an address of this machine or of a private network,
/// by how it is written: nothing is resolved. A host of one label, and a
/// number in a form only some readers take for an address, count as such.
pub fn is_local(origin: &str) -> bool {
    let rest = origin.split_once("://").map_or(origin, |(_, rest)| rest);
    if let Some(v6) = rest.strip_prefix('[') {
        let v6 = v6.split_once(']').map_or(v6, |(host, _)| host);
        return v6.parse().map_or(true, local_v6);
    }
    let host = rest.split_once(':').map_or(rest, |(host, _)| host);
    let host = host.trim_end_matches('.');
    if let Ok(v4) = host.parse() {
        return is_local_address(std::net::IpAddr::V4(v4));
    }
    let last = host.rsplit_once('.').map(|(_, last)| last);
    last.is_none_or(|last| {
        ["localhost", "local", "internal"].contains(&last)
            || last.starts_with("0x")
            || last.chars().all(|c| c.is_ascii_digit())
    })
}

/// Whether an origin names this machine or a private network literally:
/// `localhost`, or a private address written as one. The operator's own
/// list holds these, and a yes for the session covers them; a name that only
/// resolves there, a link-local address and a metadata address get neither
/// (#1355).
pub fn is_literal_local(origin: &str) -> bool {
    let host = host(origin);
    match host.parse() {
        Ok(at) => is_local_address(at) && !is_metadata_address(at),
        Err(_) => {
            let name = host.trim_end_matches('.');
            name == "localhost" || name.ends_with(".localhost")
        }
    }
}

fn host(origin: &str) -> &str {
    let rest = origin.split_once("://").map_or(origin, |(_, rest)| rest);
    match rest.strip_prefix('[') {
        Some(v6) => v6.split_once(']').map_or(v6, |(host, _)| host),
        None => rest.split_once(':').map_or(rest, |(host, _)| host),
    }
}

/// Whether the host of `origin` is written as an IP address.
pub fn is_written_as_address(origin: &str) -> bool {
    host(origin).parse::<std::net::IpAddr>().is_ok()
}

/// Link-local addresses, and those where a cloud machine reads its own
/// credentials.
pub fn is_metadata_address(at: std::net::IpAddr) -> bool {
    let v4 = |at: Ipv4Addr| {
        at.is_link_local()
            || [[100, 100, 100, 200], [192, 0, 0, 192], [168, 63, 129, 16]].contains(&at.octets())
    };
    match at {
        std::net::IpAddr::V4(at) => v4(at),
        std::net::IpAddr::V6(at) => {
            let [first, second, .., last] = at.segments();
            inner(at).is_some_and(v4)
                || first & 0xffc0 == 0xfe80
                || (first == 0xfd00 && second == 0x0ec2 && last == 0x254)
        }
    }
}

/// Whether `at` is this machine or a private network (#1355).
pub fn is_local_address(at: std::net::IpAddr) -> bool {
    if is_metadata_address(at) {
        return true;
    }
    match at {
        std::net::IpAddr::V4(at) => local_v4(at),
        std::net::IpAddr::V6(at) => local_v6(at),
    }
}

fn local_v4(at: Ipv4Addr) -> bool {
    let [first, second, ..] = at.octets();
    // 0.0.0.0/8 is this host; 100.64.0.0/10 is shared between a provider's
    // customers.
    at.is_loopback()
        || at.is_private()
        || at.is_link_local()
        || first == 0
        || (first == 100 && (64..128).contains(&second))
}

/// The IPv4 address an IPv6 address stands for: a mapped one, or one that a
/// NAT64 prefix (`64:ff9b::/96`, `64:ff9b:1::/48`) carries at its end.
fn inner(at: Ipv6Addr) -> Option<Ipv4Addr> {
    let [first, second, third, fourth, fifth, sixth, ..] = at.segments();
    let [.., a, b, c, d] = at.octets();
    let nat64 = (first, second) == (0x64, 0xff9b)
        && ((third, fourth, fifth, sixth) == (0, 0, 0, 0) || third == 1);
    at.to_ipv4_mapped()
        .or_else(|| nat64.then(|| Ipv4Addr::new(a, b, c, d)))
}

fn local_v6(at: Ipv6Addr) -> bool {
    let [first, second, third, ..] = at.segments();
    // 64:ff9b:1::/48 is for use inside one network.
    if (first, second, third) == (0x64, 0xff9b, 1) {
        return true;
    }
    if let Some(v4) = inner(at) {
        return local_v4(v4);
    }
    // fc00::/7 is unique local, fe80::/10 link local.
    at.is_loopback() || at.is_unspecified() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
}

#[cfg(test)]
mod tests {
    use super::{is_local, origin_of};

    #[test]
    fn addresses_of_this_machine_and_of_private_networks_are_told_apart() {
        for local in [
            "http://localhost:8080",
            "http://a.localhost.",
            "http://printer.local",
            "http://intranet",
            "http://127.0.0.1:9",
            "http://127.1",
            "http://2130706433",
            "http://0x7f.0x1",
            "http://10.1.2.3",
            "http://172.16.0.1",
            "https://192.168.1.1",
            "http://169.254.169.254",
            "http://100.100.0.1",
            "http://0.0.0.0",
            "http://[::1]:80",
            "http://[fd00::1]",
            "http://[fe80::1]",
            "http://[::ffff:127.0.0.1]",
            "http://[64:ff9b::10.0.0.1]",
            "http://[64:ff9b::a9fe:a9fe]",
            "http://[64:ff9b:1::1]",
        ] {
            assert!(is_local(local), "{local}");
        }
        for public in [
            "https://example.org",
            "https://docs.example.co.uk:8443",
            "http://93.184.216.34",
            "http://172.32.0.1",
            "http://[2606:2800:220:1::1]",
            "http://[64:ff9b::93.184.216.34]",
        ] {
            assert!(!is_local(public), "{public}");
        }
    }

    #[test]
    fn only_localhost_and_a_written_private_address_are_literal() {
        for literal in [
            "http://localhost:3000",
            "http://app.localhost",
            "http://127.0.0.1:8080",
            "http://192.168.1.5",
            "http://[::1]:9",
            "http://[fd00::7]",
        ] {
            assert!(super::is_literal_local(literal), "{literal}");
        }
        for other in [
            "http://intranet",
            "http://printer.local",
            "http://127.1",
            "http://2130706433",
            "http://169.254.169.254",
            "http://[fe80::1]",
            "http://[fd00:ec2::254]",
            "http://[::ffff:169.254.169.254]",
            "http://100.100.100.200",
            "http://168.63.129.16",
            "https://example.org",
            "http://93.184.216.34",
        ] {
            assert!(!super::is_literal_local(other), "{other}");
        }
    }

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
