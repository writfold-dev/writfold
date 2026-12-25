//! Which addresses a fetch reaches (#1355). This machine and a private
//! network are guarded outside open. One the operator's own list names
//! literally (`localhost`, a private address) is held. One written literally
//! and on no list is asked about, and a yes can be for the session. Anything
//! else that names or resolves to such an address, a link-local and a
//! metadata address included, is asked about every time, listed or not. A
//! redirect is judged the same way. The address the client connects to is one that was looked at here: a name
//! that resolves to a private address only when it is connected to is not
//! reached.
use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
pub use writfold_fetch::net::Resolve;
use writfold_harness::wants::At;
use writfold_harness::web::{is_literal_local, is_local, is_local_address};

/// How long the system's resolver is waited for.
const MOST: Duration = Duration::from_secs(5);

/// The machine's resolver.
pub fn system() -> Resolve {
    Arc::new(|netloc: &str| {
        let (done, found) = std::sync::mpsc::channel();
        let netloc = netloc.to_owned();
        std::thread::spawn(move || {
            done.send(netloc.to_socket_addrs().map(Iterator::collect))
                .ok();
        });
        found
            .recv_timeout(MOST)
            .unwrap_or_else(|_| Err(io::Error::from(io::ErrorKind::TimedOut)))
    })
}

/// `host:port` of an origin, as the client asks for it.
pub fn netloc(origin: &str) -> String {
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

/// Whether `origin` is this machine or a private network: as written, or as
/// its host resolves now.
pub fn guarded(origin: &str, resolve: &Resolve) -> bool {
    is_local(origin) || resolve(&netloc(origin)).is_ok_and(|found| private(&found))
}

/// Where a fetch of `origin` lies, with `listed` the operator's origins.
pub fn place(origin: &str, listed: &[String], resolve: &Resolve) -> At {
    let held = is_literal_local(origin) && listed.iter().any(|one| one == origin);
    match !held && guarded(origin, resolve) {
        true => At::Guarded,
        false => At::Beyond,
    }
}

/// The resolver of one fetch. A private address is reached only at the
/// hosts of `open_to`, or anywhere when there is no list; `refused` is set
/// when one was not.
pub fn judged(resolve: Resolve, open_to: Option<Vec<String>>, refused: Arc<AtomicBool>) -> Resolve {
    Arc::new(move |netloc: &str| {
        let found = resolve(netloc)?;
        let may = (open_to.as_ref()).is_none_or(|list| list.iter().any(|one| one == netloc));
        if !may && private(&found) {
            refused.store(true, Ordering::SeqCst);
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(found)
    })
}

#[cfg(test)]
mod tests;
