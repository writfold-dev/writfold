//! Which addresses a fetch reaches (#1355). This machine and a private
//! network are guarded outside open. One the operator's own list names
//! literally (`localhost`, a private address) is held. One written literally
//! and on no list is asked about, and a yes can be for the session. Anything
//! else that names or resolves to such an address, a link-local and a
//! metadata address included, is asked about every time, listed or not. A
//! redirect is judged the same way, and none leads to such an address that
//! the list does not hold, in open either. The address the client connects to is one that was looked at here: a name
//! that resolves to a private address only when it is connected to is not
//! reached.
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
pub use writfold_fetch::net::Resolve;
use writfold_harness::wants::{Act, At, Want};
use writfold_harness::web::{is_literal_local, is_local, is_local_address};

/// How long the system's resolver is waited for.
const MOST: Duration = Duration::from_secs(5);

/// The machine's resolver, bounded by `MOST` on the Tokio runtime (#1895).
#[cfg(not(loom))]
pub fn system() -> Resolve {
    Arc::new(|netloc: &str| {
        let netloc = netloc.to_owned();
        crate::runtime::block_on(async move {
            match tokio::time::timeout(MOST, tokio::net::lookup_host(netloc)).await {
                Ok(Ok(iter)) => Ok(iter.collect()),
                Ok(Err(err)) => Err(err),
                Err(_) => Err(io::Error::from(io::ErrorKind::TimedOut)),
            }
        })
        .unwrap_or_else(|| Err(io::Error::from(io::ErrorKind::TimedOut)))
    })
}

#[cfg(all(test, loom))]
pub fn system() -> Resolve {
    Arc::new(|_netloc: &str| Err(io::Error::from(io::ErrorKind::TimedOut)))
}

/// `host:port` of an origin, as the client asks for it: the client reads a
/// host its own way, so `127.1` is `127.0.0.1` to it.
pub fn netloc(origin: &str) -> String {
    let read = url::Url::parse(origin).ok();
    if let Some(read) = &read
        && let (Some(host), Some(port)) = (read.host_str(), read.port_or_known_default())
    {
        return format!("{host}:{port}");
    }
    let (scheme, rest) = origin.split_once("://").unwrap_or(("http", origin));
    let after = rest.rsplit_once(']').map_or(rest, |(_, after)| after);
    match after.contains(':') {
        true => rest.to_owned(),
        false if scheme == "https" => format!("{rest}:443"),
        false => format!("{rest}:80"),
    }
}

fn private(found: &[SocketAddr]) -> bool {
    found.iter().any(|at| is_local_address(at.ip()))
}

/// Where a fetch of `origin` lies, with `listed` the operator's origins,
/// and, for one that is guarded by more than a written address, what its
/// host resolves to now.
pub fn place(origin: &str, listed: &[String], resolve: &Resolve) -> (At, Vec<IpAddr>) {
    if is_literal_local(origin) {
        let held = listed.iter().any(|one| one == origin);
        let at = if held { At::Beyond } else { At::Guarded };
        return (at, Vec::new());
    }
    let found = resolve(&netloc(origin)).unwrap_or_default();
    if !is_local(origin) && !private(&found) {
        return (At::Beyond, Vec::new());
    }
    let mut found: Vec<IpAddr> = found.iter().map(SocketAddr::ip).collect();
    found.sort();
    found.dedup();
    (At::Guarded, found)
}

/// The fetch of `origin` as it is judged: the addresses follow the origin in
/// its name, so a yes is for them.
pub fn want(origin: &str, listed: &[String], resolve: &Resolve) -> Want {
    let (at, found) = place(origin, listed, resolve);
    let found = found.iter().map(IpAddr::to_string);
    let name = std::iter::once(origin.to_owned()).chain(found).collect();
    Want::new(Act::Fetch, at, name)
}

/// The resolver of a fetch of `origin` that was judged by the addresses
/// after it in `name`: the client is handed those and no other.
pub fn pinned(resolve: Resolve, origin: &str, name: &[String]) -> Resolve {
    let host = netloc(origin);
    let found: Vec<IpAddr> = (name.iter().skip(1))
        .filter_map(|one| one.parse().ok())
        .collect();
    Arc::new(move |netloc: &str| {
        if netloc != host {
            return resolve(netloc);
        }
        let port = netloc
            .rsplit_once(':')
            .and_then(|(_, port)| port.parse().ok());
        let port = port.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        match found.is_empty() {
            true => Err(io::Error::from(io::ErrorKind::NotFound)),
            false => Ok(found.iter().map(|ip| SocketAddr::new(*ip, port)).collect()),
        }
    })
}

/// The resolver of one fetch. A private address is reached only at the
/// hosts of `open_to`; `refused` is set when one was not.
pub fn judged(resolve: Resolve, open_to: Vec<String>, refused: Arc<AtomicBool>) -> Resolve {
    Arc::new(move |netloc: &str| {
        let found = resolve(netloc)?;
        let may = open_to.iter().any(|one| one == netloc);
        if !may && private(&found) {
            refused.store(true, Ordering::SeqCst);
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(found)
    })
}

#[cfg(test)]
mod tests;
