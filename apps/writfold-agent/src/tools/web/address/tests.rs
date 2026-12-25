use super::*;

/// A resolver that knows these names and no other.
fn fixed() -> Resolve {
    Arc::new(|netloc: &str| {
        let ip = match netloc.rsplit_once(':').map(|(host, _)| host) {
            Some("intra.example") => "10.0.0.7",
            Some("meta.example") => "169.254.169.254",
            Some("six.example") => "fd00::1",
            Some("public.example") => "93.184.216.34",
            _ => return Err(io::Error::from(io::ErrorKind::NotFound)),
        };
        let ip: std::net::IpAddr = ip.parse().map_err(io::Error::other)?;
        Ok(vec![SocketAddr::new(ip, 80)])
    })
}

#[test]
fn an_origin_is_guarded_as_written_or_as_it_resolves() {
    for origin in [
        "http://127.0.0.1:8000",
        "http://[fe80::1]",
        "http://localhost",
        "https://intra.example",
        "http://meta.example",
        "https://six.example:8443",
    ] {
        assert_eq!(place(origin, &[], &fixed()).0, At::Guarded, "{origin}");
    }
    for origin in ["https://public.example", "https://unknown.example"] {
        assert_eq!(place(origin, &[], &fixed()).0, At::Beyond, "{origin}");
    }
}

#[test]
fn a_host_is_named_with_its_port() {
    assert_eq!(netloc("http://a.example"), "a.example:80");
    assert_eq!(netloc("https://a.example"), "a.example:443");
    assert_eq!(netloc("https://a.example:8443"), "a.example:8443");
    assert_eq!(netloc("http://[::1]"), "[::1]:80");
    assert_eq!(netloc("http://[::1]:9"), "[::1]:9");
    // As the client asks for it, however the address was written.
    assert_eq!(netloc("http://127.1:8000"), "127.0.0.1:8000");
    assert_eq!(netloc("http://2130706433"), "127.0.0.1:80");
    assert_eq!(netloc("http://[0:0:0:0:0:0:0:1]:9"), "[::1]:9");
}

#[test]
fn a_private_address_is_connected_to_only_where_it_was_judged() {
    let refused = Arc::new(AtomicBool::new(false));
    let none = judged(fixed(), Vec::new(), Arc::clone(&refused));
    assert!(none("public.example:443").is_ok());
    assert!(!refused.load(Ordering::SeqCst));
    assert!(none("intra.example:443").is_err());
    assert!(refused.load(Ordering::SeqCst));
    let one = judged(
        fixed(),
        vec!["intra.example:443".into()],
        Arc::clone(&refused),
    );
    assert!(one("intra.example:443").is_ok());
    assert!(one("meta.example:80").is_err());
}

#[test]
fn the_operators_list_holds_only_an_address_written_literally() {
    let listed = [
        "http://127.0.0.1:8000",
        "http://localhost",
        "https://intra.example",
        "http://169.254.169.254",
    ]
    .map(str::to_owned);
    for (origin, at) in [
        ("http://127.0.0.1:8000", At::Beyond),
        ("http://localhost", At::Beyond),
        // Another port is another origin.
        ("http://127.0.0.1:8001", At::Guarded),
        ("https://intra.example", At::Guarded),
        ("http://169.254.169.254", At::Guarded),
        ("https://public.example", At::Beyond),
    ] {
        assert_eq!(place(origin, &listed, &fixed()).0, at, "{origin}");
    }
}

#[test]
fn a_judged_name_carries_the_addresses_a_yes_is_for() {
    let named = want("https://intra.example", &[], &fixed()).name;
    assert_eq!(named, ["https://intra.example", "10.0.0.7"]);
    let public = want("https://public.example", &[], &fixed()).name;
    assert_eq!(public, ["https://public.example"]);
    // The client is handed those addresses, whatever the name says by then.
    let pinned = pinned(fixed(), "https://public.example", &named);
    let got = pinned("public.example:443").unwrap_or_default();
    assert_eq!(
        got,
        ["10.0.0.7:443".parse::<SocketAddr>().ok()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
    );
    assert!(pinned("meta.example:80").is_ok_and(|got| !got.is_empty()));
}
