//! The network adapter against a local server: no real network is ever
//! opened. Each test starts a server on 127.0.0.1, lists it in the config's
//! allowlist and runs the real binary.
mod own_home;
#[path = "http/server.rs"]
mod server;

use server::{Dir, Test, config, reply, serve, stream};
use std::net::TcpListener;
use std::time::Duration;
use writfold_sources::snapshot::Snapshot;

fn page(path: &str, _: &str) -> Vec<u8> {
    match path {
        "/robots.txt" => reply(404, &[], "no"),
        _ => reply(
            200,
            &[
                ("Content-Type", "text/html"),
                ("ETag", "\"v1\""),
                ("Set-Cookie", "session=hunter2"),
            ],
            "<h1>spec</h1>\n",
        ),
    }
}

#[test]
fn a_page_is_fetched_kept_and_cited_from_the_local_server() -> Test {
    let s = serve(page)?;
    let d = Dir::new(
        "kept",
        &config(&[&s.origin], &[&format!("{}/spec", s.origin)], ""),
    )?;
    let (code, text) = d.run()?;
    assert_eq!(code, 0, "{text}");
    assert_eq!(s.paths(), ["/robots.txt", "/spec"]);
    assert!(
        s.requests()
            .iter()
            .all(|r| r.contains("ua=writfold-crawl/")),
        "{:?}",
        s.requests()
    );
    let r = d.report()?;
    assert_eq!(r.counts.get("kept"), Some(&1));
    let all = d.everything();
    assert!(
        all.contains("<h1>spec</h1>") && all.contains("\"etag\": \"\\\"v1\\\"\""),
        "{all}"
    );
    assert!(
        !all.contains("hunter2"),
        "a header the record does not keep must not be written"
    );
    let rec = std::fs::read_dir(d.0.join("store/snapshots"))?
        .flatten()
        .next()
        .ok_or("no dir")?;
    let rec = std::fs::read(rec.path().join("body.html.snapshot.json"))?;
    let rec = Snapshot::parse(&rec).ok_or("not a record")?;
    assert!(
        rec.by
            .as_deref()
            .is_some_and(|b| b.starts_with("writfold-crawl "))
    );
    Ok(())
}

#[test]
fn a_second_run_inside_the_lifetime_asks_nothing() -> Test {
    let s = serve(page)?;
    let d = Dir::new(
        "again",
        &config(&[&s.origin], &[&format!("{}/spec", s.origin)], ""),
    )?;
    assert_eq!(d.run()?.0, 0);
    let before = s.requests().len();
    assert_eq!(d.run()?.0, 0);
    assert_eq!(
        s.requests().len(),
        before,
        "a fresh copy is reused without a request"
    );
    assert_eq!(d.report()?.counts.get("reused"), Some(&1));
    Ok(())
}

#[test]
fn an_expired_copy_is_asked_again_with_its_validator() -> Test {
    let s = serve(|p, inm| match (p, inm) {
        ("/robots.txt", _) => reply(404, &[], ""),
        (_, "\"v1\"") => reply(304, &[("ETag", "\"v1\"")], ""),
        _ => reply(200, &[("ETag", "\"v1\"")], "body\n"),
    })?;
    let cfg = config(&[&s.origin], &[&format!("{}/p", s.origin)], "").replace("1d", "0h");
    let d = Dir::new("validator", &cfg)?;
    assert_eq!(d.run()?.0, 0);
    std::thread::sleep(Duration::from_millis(1100));
    let (code, text) = d.run()?;
    assert_eq!(code, 0, "{text}");
    assert!(
        s.requests().iter().any(|r| r.ends_with("inm=\"v1\"")),
        "{:?}",
        s.requests()
    );
    assert_eq!(d.report()?.counts.get("reused"), Some(&1));
    Ok(())
}

#[test]
fn robots_forbidding_or_failing_stops_the_seed_unfetched() -> Test {
    for (name, robots, word) in [
        (
            "forbid",
            reply(200, &[], "User-agent: *\nDisallow: /spec\n"),
            "denied",
        ),
        ("fail", reply(503, &[], ""), "unavailable"),
    ] {
        let body = robots.clone();
        let s = serve(move |p, _| {
            if p == "/robots.txt" {
                body.clone()
            } else {
                reply(200, &[], "x")
            }
        })?;
        let d = Dir::new(
            name,
            &config(&[&s.origin], &[&format!("{}/spec", s.origin)], ""),
        )?;
        let (code, text) = d.run()?;
        assert_eq!(code, 2, "{name}: {text}");
        assert_eq!(d.report()?.counts.get(word), Some(&1), "{name}");
        assert_eq!(
            s.paths(),
            ["/robots.txt"],
            "{name}: the page was never requested"
        );
    }
    Ok(())
}

#[test]
fn robots_allowing_a_longer_path_and_a_missing_file_let_the_seed_through() -> Test {
    let s = serve(|p, _| match p {
        "/robots.txt" => reply(
            200,
            &[],
            "User-agent: writfold-crawl\nDisallow: /\nAllow: /spec\n",
        ),
        _ => reply(200, &[], "ok\n"),
    })?;
    let d = Dir::new(
        "allow",
        &config(
            &[&s.origin],
            &[
                &format!("{}/spec", s.origin),
                &format!("{}/other", s.origin),
            ],
            "",
        ),
    )?;
    let (code, _) = d.run()?;
    assert_eq!(code, 2);
    let r = d.report()?;
    assert_eq!(
        (r.counts.get("kept"), r.counts.get("denied")),
        (Some(&1), Some(&1))
    );
    assert_eq!(
        s.paths().iter().filter(|p| *p == "/robots.txt").count(),
        1,
        "robots.txt is read once per origin"
    );
    Ok(())
}

#[test]
fn a_redirect_inside_the_allowlist_is_followed_and_keeps_the_seed_address() -> Test {
    let s = serve(|p, _| match p {
        "/robots.txt" => reply(404, &[], ""),
        "/old" => reply(301, &[("Location", "/new/")], ""),
        _ => reply(200, &[("Content-Type", "text/plain")], "moved\n"),
    })?;
    let seed = format!("{}/old", s.origin);
    let d = Dir::new("redirect", &config(&[&s.origin], &[&seed], ""))?;
    let (code, text) = d.run()?;
    assert_eq!(code, 0, "{text}");
    assert_eq!(s.paths(), ["/robots.txt", "/old", "/new/"]);
    let all = d.everything();
    assert!(all.contains(&format!("\"locator\": \"{seed}\"")), "{all}");
    Ok(())
}

#[test]
fn a_redirect_off_the_allowlist_is_denied_and_never_requested() -> Test {
    let other = serve(page)?;
    let target = format!("{}/spec", other.origin);
    let s = serve(move |p, _| match p {
        "/robots.txt" => reply(404, &[], ""),
        _ => reply(302, &[("Location", &target)], ""),
    })?;
    let d = Dir::new(
        "left",
        &config(&[&s.origin], &[&format!("{}/go", s.origin)], ""),
    )?;
    let (code, text) = d.run()?;
    assert_eq!(code, 2, "{text}");
    assert_eq!(d.report()?.counts.get("denied"), Some(&1));
    assert!(
        other.requests().is_empty(),
        "the unlisted origin was contacted"
    );
    Ok(())
}

#[test]
fn a_redirect_loop_or_a_credentialed_location_ends_without_echo() -> Test {
    let s = serve(|p, _| match p {
        "/robots.txt" => reply(404, &[], ""),
        "/loop" => reply(302, &[("Location", "/loop")], ""),
        _ => reply(302, &[("Location", "http://me:hunter2@127.0.0.1/x")], ""),
    })?;
    let seeds = [format!("{}/loop", s.origin), format!("{}/cred", s.origin)];
    let d = Dir::new("loop", &config(&[&s.origin], &[&seeds[0], &seeds[1]], ""))?;
    let (code, text) = d.run()?;
    assert_eq!(code, 3, "{text}");
    let r = d.report()?;
    assert_eq!(
        (r.counts.get("error"), r.counts.get("unavailable")),
        (Some(&1), Some(&1))
    );
    assert!(!text.contains("hunter2") && !d.everything().contains("hunter2"));
    Ok(())
}

#[test]
fn a_body_over_the_cap_is_an_error_and_nothing_is_stored() -> Test {
    let big = "x".repeat(100);
    for (name, declared) in [("declared", true), ("streamed", false)] {
        let body = big.clone();
        let s = serve(move |p, _| match (p, declared) {
            ("/robots.txt", _) => reply(404, &[], ""),
            (_, true) => reply(200, &[], &body),
            (_, false) => stream(&body),
        })?;
        let cfg = config(
            &[&s.origin],
            &[&format!("{}/big", s.origin)],
            "max_bytes = 10",
        );
        let d = Dir::new(name, &cfg)?;
        let (code, text) = d.run()?;
        assert_eq!(code, 3, "{name}: {text}");
        assert!(
            !d.0.join("store").exists() || !d.everything().contains("xxxx"),
            "{name}"
        );
        assert_eq!(d.report()?.counts.get("error"), Some(&1), "{name}");
    }
    Ok(())
}

#[test]
fn a_slow_server_is_cut_off_at_the_time_cap() -> Test {
    let s = serve(|p, _| {
        if p != "/robots.txt" {
            std::thread::sleep(Duration::from_secs(45));
        }
        reply(200, &[], "late\n")
    })?;
    let cfg = config(
        &[&s.origin],
        &[&format!("{}/slow", s.origin)],
        "timeout = 1",
    );
    let d = Dir::new("slow", &cfg)?;
    let started = std::time::Instant::now();
    let (code, text) = d.run()?;
    assert_eq!(code, 2, "{text}");
    assert!(
        started.elapsed() < Duration::from_secs(45),
        "the cap did not cut the request"
    );
    assert_eq!(d.report()?.counts.get("unavailable"), Some(&1));
    Ok(())
}

#[test]
fn statuses_map_to_outcomes_and_no_body_is_logged() -> Test {
    for (status, word, code) in [
        (404, "gone", 2),
        (403, "denied", 2),
        (503, "unavailable", 2),
        (418, "error", 3),
    ] {
        let s = serve(move |p, _| match p {
            "/robots.txt" => reply(404, &[], ""),
            _ => reply(status, &[], "secret-body"),
        })?;
        let d = Dir::new(
            &format!("s{status}"),
            &config(&[&s.origin], &[&format!("{}/p", s.origin)], ""),
        )?;
        let (got, text) = d.run()?;
        assert_eq!(got, code, "{status}: {text}");
        assert_eq!(d.report()?.counts.get(word), Some(&1), "{status}");
        assert!(
            !text.contains("secret-body") && !d.everything().contains("secret-body"),
            "{status}"
        );
    }
    Ok(())
}

#[test]
fn a_dead_port_is_unavailable_not_a_crash() -> Test {
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let origin = format!("http://127.0.0.1:{port}");
    let d = Dir::new("dead", &config(&[&origin], &[&format!("{origin}/p")], ""))?;
    let (code, text) = d.run()?;
    assert_eq!(code, 2, "{text}");
    Ok(())
}
