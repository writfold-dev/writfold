//! Plain HTTPS/loopback GET transport for background self-update (#1381).
//! Sends zero user, project, or session data: only `User-Agent: writfold/<V>`.
use std::io::Read;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(15);
/// Maximum size accepted for `install.sh` manifest (256 KiB).
pub const MAX_MANIFEST_BYTES: u64 = 256 << 10;
/// Maximum size accepted for a single release binary (64 MiB).
pub const MAX_BINARY_BYTES: u64 = 64 << 20;

/// Only HTTPS or loopback (`127.0.0.1`, `[::1]`, `localhost`) URLs are allowed.
fn url_allowed(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    if let Some(rest) = url.strip_prefix("http://") {
        let host = rest.split('/').next().unwrap_or("");
        return host == "localhost"
            || host.starts_with("localhost:")
            || host == "127.0.0.1"
            || host.starts_with("127.0.0.1:")
            || host == "[::1]"
            || host.starts_with("[::1]:");
    }
    false
}

/// Perform a plain `GET` with bounded read size and rustls TLS.
pub fn get_bytes(url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    if !url_allowed(url) {
        return Err(format!("refused non-HTTPS update URL: {url}"));
    }
    let agent = ureq::AgentBuilder::new()
        .user_agent(crate::AGENT)
        .redirects(5)
        .timeout(TIMEOUT)
        .build();
    let resp = agent
        .get(url)
        .call()
        .map_err(|why| format!("GET {url} failed: {why}"))?;
    let mut out = Vec::new();
    let limit = max_bytes.saturating_add(1);
    resp.into_reader()
        .take(limit)
        .read_to_end(&mut out)
        .map_err(|why| format!("reading {url} failed: {why}"))?;
    if u64::try_from(out.len()).unwrap_or(u64::MAX) > max_bytes {
        return Err(format!("response from {url} exceeded {max_bytes} bytes"));
    }
    Ok(out)
}
