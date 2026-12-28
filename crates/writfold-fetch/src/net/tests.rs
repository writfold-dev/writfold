//! The https path against a local TLS server on 127.0.0.1. The server holds a
//! self-signed certificate from `tests/data/tls`; the client trusts exactly
//! the certificate a test names and nothing else, so no real network and no
//! system trust store is involved.
use super::{HOPS_CAP, Net};
use crate::fetch::{Fetch, Got};
use crate::url;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ClientConfig, RootCertStore, ServerConfig, ServerConnection, Stream};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauten::cap::{HttpEndpoint, RedirectPolicy};
use writfold_core::crawl::Robots;

macro_rules! fixture {
    ($name:literal) => {
        include_bytes!(concat!("../../tests/data/tls/", $name))
    };
}

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn certs(pem: &[u8]) -> Vec<CertificateDer<'static>> {
    CertificateDer::pem_slice_iter(pem).flatten().collect()
}

/// Serve `chain`/`key` over TLS: 404 for robots.txt, a page otherwise.
/// Returns the origin and a count of requests that got past the handshake.
fn serve(
    chain: &[u8],
    key: &[u8],
) -> Result<(String, Arc<AtomicUsize>), Box<dyn std::error::Error>> {
    let key = PrivateKeyDer::from_pem_slice(key)?;
    let config = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certs(chain), key)?;
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let origin = format!("https://127.0.0.1:{}", listener.local_addr()?.port());
    let served = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&served);
    std::thread::spawn(move || {
        for tcp in listener.incoming().flatten() {
            let (config, count) = (Arc::clone(&config), Arc::clone(&count));
            std::thread::spawn(move || answer(tcp, config, &count));
        }
    });
    Ok((origin, served))
}

fn answer(mut tcp: std::net::TcpStream, config: Arc<ServerConfig>, served: &AtomicUsize) {
    let Ok(mut conn) = ServerConnection::new(config) else {
        return;
    };
    let mut tls = Stream::new(&mut conn, &mut tcp);
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if tls.read_exact(&mut byte).is_err() {
            return;
        }
        head.push(byte[0]);
    }
    served.fetch_add(1, Ordering::SeqCst);
    let robots = head.starts_with(b"GET /robots.txt");
    let (status, body) = if robots { (404, "") } else { (200, "secure\n") };
    let reply = format!(
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = tls.write_all(reply.as_bytes());
    let _ = tls.flush();
    tls.conn.send_close_notify();
    let _ = tls.flush();
}

/// A fetcher that trusts exactly `trusted` (PEM) and nothing else.
fn fetcher<'a>(
    trusted: &[u8],
    endpoints: &'a [HttpEndpoint],
) -> Result<Net<'a>, Box<dyn std::error::Error>> {
    let mut roots = RootCertStore::empty();
    for cert in certs(trusted) {
        roots.add(cert)?;
    }
    let config = ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let agent = Net::builder(10).tls_config(Arc::new(config)).build();
    Ok(Net::with_agent(agent, endpoints, 1 << 20))
}

fn endpoints_for(origins: &[String]) -> Result<Vec<HttpEndpoint>, Box<dyn std::error::Error>> {
    origins
        .iter()
        .map(|origin| {
            let (scheme, host, port) = url::parse_origin(origin).ok_or("invalid test origin")?;
            Ok(HttpEndpoint::new(
                scheme,
                host,
                port,
                RedirectPolicy::SameOriginMaxHops(HOPS_CAP),
            )?)
        })
        .collect()
}

/// A failed handshake: robots.txt, the first request, cannot be read, so the
/// origin stops as unavailable (or the page request itself failed).
fn refused(got: &Got) -> bool {
    matches!(got, Got::Failed(_) | Got::Robots(Robots::Failed))
}

fn get(server: (&[u8], &[u8]), trusted: &[u8]) -> Result<(Got, usize), Box<dyn std::error::Error>> {
    let (origin, served) = serve(server.0, server.1)?;
    let endpoints = endpoints_for(std::slice::from_ref(&origin))?;
    let net = fetcher(trusted, &endpoints)?;
    let got = net.get(&format!("{origin}/page"), None);
    Ok((got, served.load(Ordering::SeqCst)))
}

#[test]
fn a_certificate_the_client_trusts_for_the_address_is_accepted()
-> Result<(), Box<dyn std::error::Error>> {
    let good = (
        fixture!("good.pem").as_slice(),
        fixture!("good.key").as_slice(),
    );
    let (got, served) = get(good, good.0)?;
    match got {
        Got::Reply(r) => assert_eq!((r.status, r.body.as_slice()), (200, b"secure\n".as_slice())),
        _ => return Err("the trusted certificate was refused".into()),
    }
    assert_eq!(served, 2, "robots.txt and the page");
    Ok(())
}

#[test]
fn a_certificate_for_another_hostname_is_refused_before_any_request()
-> Result<(), Box<dyn std::error::Error>> {
    let wrong = (
        fixture!("wrong.pem").as_slice(),
        fixture!("wrong.key").as_slice(),
    );
    // The client trusts this very certificate, so only the name can fail.
    let (got, served) = get(wrong, wrong.0)?;
    assert!(refused(&got), "a wrong name must not be fetched");
    assert_eq!(served, 0, "no request crossed the failed handshake");
    Ok(())
}

#[test]
fn http_endpoint_redirect_policy_blocks_cross_origin_and_excess_hops()
-> Result<(), Box<dyn std::error::Error>> {
    let ep = HttpEndpoint::new(
        "https",
        "example.org",
        443,
        RedirectPolicy::SameOriginMaxHops(HOPS_CAP),
    )?;
    let net = Net::new(std::slice::from_ref(&ep), 1 << 20, 10);
    assert!(net.listed("https://example.org/spec"));
    assert!(!net.listed("https://other.org/spec"));
    assert!(net.redirect_permitted("https://example.org/next", 0));
    assert!(net.redirect_permitted("https://example.org/next", HOPS_CAP - 1));
    assert!(!net.redirect_permitted("https://example.org/next", HOPS_CAP));
    assert!(!net.redirect_permitted("http://169.254.169.254/latest/meta-data", 0));

    let deny = HttpEndpoint::new("https", "example.org", 443, RedirectPolicy::Deny)?;
    let deny_net = Net::new(std::slice::from_ref(&deny), 1 << 20, 10);
    assert!(deny_net.listed("https://example.org/spec"));
    assert!(!deny_net.redirect_permitted("https://example.org/next", 0));
    Ok(())
}

#[test]
fn a_certificate_nobody_trusts_is_refused_before_any_request()
-> Result<(), Box<dyn std::error::Error>> {
    let rogue = (
        fixture!("untrusted.pem").as_slice(),
        fixture!("untrusted.key").as_slice(),
    );
    // Trusts a different self-signed certificate for the same address.
    let (got, served) = get(rogue, fixture!("good.pem"))?;
    assert!(
        refused(&got),
        "an untrusted certificate must not be fetched"
    );
    assert_eq!(served, 0);
    Ok(())
}
