//! Native async HTTP/1.1 + rustls wire transport for provider requests (#1895).
//!
//! Uses `tokio::net::TcpStream` + `tokio-rustls` (reusing the workspace's
//! `rustls` + `ring` + `webpki-roots` stack; zero OpenSSL, zero C build deps).
//! Every socket operation races against cooperative cancellation and idle/total
//! deadlines inside `tokio::select!`, so an `Esc`/stop closes the socket
//! immediately without leaving blocked threads behind.
use super::super::retry::Failure;
use super::body::{BodySink, ParsedHead, read_chunked, read_error_body, read_head, read_plain};
use super::{Got, Limits, Lost, status_fault, summary};
use crate::providers::{Wire as Protocol, key::Held};
#[cfg(not(loom))]
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(loom))]
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
#[cfg(not(loom))]
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio::time::Instant;
#[cfg(not(loom))]
use tokio_rustls::TlsConnector;
#[cfg(not(loom))]
use url::Host;
use url::Url;
use writfold_core::native::picture::Fault;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(120);
const CATALOG_TIMEOUT: Duration = Duration::from_secs(10);
const CATALOG_CAP: usize = 4 << 20;

pub(super) trait Wire: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Wire for T {}

pub(super) struct Cancel<'a> {
    pub flag: &'a AtomicBool,
    pub wake: Option<&'a Notify>,
}

impl Cancel<'_> {
    pub(super) fn check(&self) -> Result<(), String> {
        if self.flag.load(Ordering::Relaxed) {
            return Err("interrupted".to_owned());
        }
        Ok(())
    }

    pub(super) async fn wait(&self) {
        if self.flag.load(Ordering::Relaxed) {
            return;
        }
        match self.wake {
            Some(wake) => loop {
                let notified = wake.notified();
                if self.flag.load(Ordering::Relaxed) {
                    return;
                }
                notified.await;
                if self.flag.load(Ordering::Relaxed) {
                    return;
                }
            },
            None => {
                let mut tick = tokio::time::interval(Duration::from_millis(10));
                loop {
                    tick.tick().await;
                    if self.flag.load(Ordering::Relaxed) {
                        return;
                    }
                }
            }
        }
    }
}

pub(super) enum HeadErr {
    Connect(String),
    Other(String),
    Timeout,
    Interrupted,
}

#[cfg(not(loom))]
fn tls_connector() -> Result<&'static TlsConnector, String> {
    static CONNECTOR: OnceLock<Result<TlsConnector, String>> = OnceLock::new();
    let res = CONNECTOR.get_or_init(|| {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|err| format!("TLS configuration failed: {err}"))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(TlsConnector::from(Arc::new(config)))
    });
    res.as_ref().map_err(Clone::clone)
}

#[cfg(all(test, loom))]
async fn open_stream(_parsed: &Url) -> Result<Box<dyn Wire>, HeadErr> {
    Err(HeadErr::Connect(
        "network disabled under cfg(loom)".to_owned(),
    ))
}

#[cfg(not(loom))]
async fn open_stream(parsed: &Url) -> Result<Box<dyn Wire>, HeadErr> {
    let port = parsed
        .port_or_known_default()
        .ok_or_else(|| HeadErr::Connect("missing port".to_owned()))?;
    let tcp = match parsed.host() {
        Some(Host::Ipv4(ip)) => TcpStream::connect(SocketAddr::new(IpAddr::V4(ip), port)).await,
        Some(Host::Ipv6(ip)) => TcpStream::connect(SocketAddr::new(IpAddr::V6(ip), port)).await,
        Some(Host::Domain(domain)) => TcpStream::connect((domain, port)).await,
        None => return Err(HeadErr::Connect("missing host".to_owned())),
    }
    .map_err(|err| HeadErr::Connect(format!("the request failed ({:?})", err.kind())))?;
    let _ = tcp.set_nodelay(true);
    if parsed.scheme() != "https" {
        return Ok(Box::new(tcp));
    }
    let host_name = match parsed.host() {
        Some(Host::Domain(d)) => d.to_owned(),
        Some(Host::Ipv4(ip)) => ip.to_string(),
        Some(Host::Ipv6(ip)) => ip.to_string(),
        None => return Err(HeadErr::Connect("missing TLS host".to_owned())),
    };
    let server = rustls::pki_types::ServerName::try_from(host_name)
        .map_err(|_| HeadErr::Connect("invalid TLS server name".to_owned()))?;
    let connector = tls_connector().map_err(HeadErr::Other)?;
    let tls = connector
        .connect(server, tcp)
        .await
        .map_err(|err| HeadErr::Other(format!("the request failed ({:?})", err.kind())))?;
    Ok(Box::new(tls))
}

fn format_request(
    method: &str,
    parsed: &Url,
    auth: &str,
    extra: &[(&str, &str)],
    body: &[u8],
) -> Vec<u8> {
    let host = parsed.host_str().unwrap_or("");
    let host_hdr = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    };
    let target = match parsed.query() {
        Some(q) => format!("{}?{q}", parsed.path()),
        None => parsed.path().to_owned(),
    };
    let mut raw = format!(
        "{method} {target} HTTP/1.1\r\nHost: {host_hdr}\r\nUser-Agent: {}\r\nAuthorization: {auth}\r\nConnection: close\r\n",
        crate::AGENT,
    );
    for (name, value) in extra {
        raw.push_str(name);
        raw.push_str(": ");
        raw.push_str(value);
        raw.push_str("\r\n");
    }
    if !body.is_empty() || method == "POST" {
        raw.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    raw.push_str("\r\n");
    let mut bytes = raw.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

pub(super) async fn raced<T, F>(
    cancel: &Cancel<'_>,
    deadline: Instant,
    fut: F,
) -> Result<T, HeadErr>
where
    F: std::future::Future<Output = Result<T, HeadErr>>,
{
    match crate::runtime::race(cancel.wait(), tokio::time::timeout_at(deadline, fut)).await {
        crate::runtime::Either::First(()) => Err(HeadErr::Interrupted),
        crate::runtime::Either::Second(Ok(res)) => res,
        crate::runtime::Either::Second(Err(_)) => Err(HeadErr::Timeout),
    }
}

/// One async HTTP/1.1 POST attempt to `{base}{protocol.path()}`.
pub(super) async fn post_once(
    (base, protocol, key, limits): (&str, Protocol, &Held, Limits),
    body: &str,
    cancel: &Cancel<'_>,
    tap: &mut dyn FnMut(&[u8]),
) -> super::Attempt {
    let url = format!("{base}{}", protocol.path());
    let auth = match key.authorize_header(&url) {
        Ok(auth) => auth,
        Err(why) => {
            return Ok(Err((
                Failure::Other,
                Lost {
                    why: key.secret().scrub(&why),
                    head: Vec::new(),
                    fault: Fault::Unsent,
                    status: None,
                },
            )));
        }
    };
    cancel.check()?;
    let parsed = Url::parse(&url).map_err(|err| format!("invalid provider URL: {err}"))?;
    let total_at = Instant::now() + limits.total;
    let connect_at = total_at.min(Instant::now() + CONNECT_TIMEOUT);
    let mut stream = match raced(cancel, connect_at, open_stream(&parsed)).await {
        Ok(stream) => stream,
        Err(err) => return map_head_err(err, key),
    };
    let raw = format_request(
        "POST",
        &parsed,
        &auth,
        &[
            ("Content-Type", "application/json"),
            ("Accept", "text/event-stream"),
        ],
        body.as_bytes(),
    );
    let write_at = total_at.min(Instant::now() + WRITE_TIMEOUT);
    if let Err(err) = raced(cancel, write_at, async {
        stream
            .write_all(&raw)
            .await
            .map_err(|err| HeadErr::Other(format!("the request failed ({:?})", err.kind())))
    })
    .await
    {
        return map_head_err(err, key);
    }
    let head_at = total_at.min(Instant::now() + limits.idle);
    let (head, rest) = match read_head(&mut *stream, cancel, head_at).await {
        Ok(pair) => pair,
        Err(err) => return map_head_err(err, key),
    };
    if head.status != 200 {
        return handle_non_200(head, rest, &mut *stream, (protocol, key, cancel, total_at)).await;
    }
    let mut got = Got {
        body: Vec::new(),
        cut: None,
        head: head.kept,
    };
    let mut sink = BodySink { got: &mut got, tap };
    if head.chunked {
        read_chunked(&mut *stream, rest, (cancel, limits, total_at), &mut sink).await?;
    } else {
        read_plain(
            &mut *stream,
            rest,
            head.content_length,
            (cancel, limits, total_at),
            &mut sink,
        )
        .await?;
    }
    Ok(Ok(got))
}

fn map_head_err(err: HeadErr, key: &Held) -> super::Attempt {
    match err {
        HeadErr::Interrupted => Err("interrupted".to_owned()),
        HeadErr::Timeout => Err("the provider took too long".to_owned()),
        HeadErr::Connect(why) => Ok(Err((
            Failure::Connect,
            Lost {
                why: key.secret().scrub(&why),
                head: Vec::new(),
                fault: Fault::Unsent,
                status: None,
            },
        ))),
        HeadErr::Other(why) => Ok(Err((
            Failure::Other,
            Lost {
                why: key.secret().scrub(&why),
                head: Vec::new(),
                fault: Fault::Other,
                status: None,
            },
        ))),
    }
}

async fn handle_non_200(
    head: ParsedHead,
    rest: Vec<u8>,
    stream: &mut dyn Wire,
    (protocol, key, cancel, total_at): (Protocol, &Held, &Cancel<'_>, Instant),
) -> super::Attempt {
    let code = head.status;
    if (300..400).contains(&code) {
        let why = format!("status {code}: a redirect, which is not followed");
        return Ok(Err((
            super::failure_for(protocol, code, "", None),
            Lost {
                why: key.secret().scrub(&why),
                head: head.kept,
                fault: status_fault(code),
                status: Some(code),
            },
        )));
    }
    let deadline = total_at.min(Instant::now() + Duration::from_secs(5));
    let text = read_error_body(stream, rest, head.chunked, cancel, deadline).await;
    let how = super::failure_for(protocol, code, &text, head.retry_after);
    let why = key.secret().scrub(&summary(code, &text));
    Ok(Err((
        how,
        Lost {
            why,
            head: head.kept,
            fault: status_fault(code),
            status: Some(code),
        },
    )))
}

/// Async GET `{base}/models` for [`super::Endpoint::catalog`].
pub(super) async fn get_catalog(base: &str, key: &Held) -> Result<serde_json::Value, String> {
    let url = format!("{base}/models");
    let scrubbed = |why: String| key.secret().scrub(&why);
    let auth = key.authorize_header(&url)?;
    let parsed = Url::parse(&url).map_err(|err| scrubbed(err.to_string()))?;
    let flag = AtomicBool::new(false);
    let cancel = Cancel {
        flag: &flag,
        wake: None,
    };
    let deadline = Instant::now() + CATALOG_TIMEOUT;
    let mut stream = raced(&cancel, deadline, open_stream(&parsed))
        .await
        .map_err(|err| scrubbed(head_err_text(err)))?;
    let raw = format_request("GET", &parsed, &auth, &[], &[]);
    raced(&cancel, deadline, async {
        stream
            .write_all(&raw)
            .await
            .map_err(|err| HeadErr::Other(err.to_string()))
    })
    .await
    .map_err(|err| scrubbed(head_err_text(err)))?;
    let (head, rest) = read_head(&mut *stream, &cancel, deadline)
        .await
        .map_err(|err| scrubbed(head_err_text(err)))?;
    if head.status != 200 {
        return Err(scrubbed(format!("status {}", head.status)));
    }
    let mut got = Got {
        body: Vec::new(),
        cut: None,
        head: head.kept,
    };
    let limits = Limits {
        idle: CATALOG_TIMEOUT,
        total: CATALOG_TIMEOUT,
        cap: CATALOG_CAP,
    };
    let mut noop = |_: &[u8]| {};
    let mut sink = BodySink {
        got: &mut got,
        tap: &mut noop,
    };
    if head.chunked {
        read_chunked(&mut *stream, rest, (&cancel, limits, deadline), &mut sink)
            .await
            .map_err(scrubbed)?;
    } else {
        read_plain(
            &mut *stream,
            rest,
            head.content_length,
            (&cancel, limits, deadline),
            &mut sink,
        )
        .await
        .map_err(scrubbed)?;
    }
    let text = String::from_utf8(got.body).map_err(|err| scrubbed(err.to_string()))?;
    serde_json::from_str(&text).map_err(|err| format!("the answer is not JSON: {err}"))
}

fn head_err_text(err: HeadErr) -> String {
    match err {
        HeadErr::Connect(why) | HeadErr::Other(why) => why,
        HeadErr::Timeout => "the request timed out".to_owned(),
        HeadErr::Interrupted => "interrupted".to_owned(),
    }
}
