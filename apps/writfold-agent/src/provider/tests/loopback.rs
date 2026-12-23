//! A server on this machine that plays recorded responses, one per
//! connection, and keeps what it was sent.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

pub struct Reply {
    pub status: u16,
    /// Whole header lines beside the usual ones.
    pub head: String,
    pub body: Vec<u8>,
}

pub fn ok(body: &str) -> Reply {
    Reply {
        status: 200,
        head: String::new(),
        body: body.as_bytes().to_vec(),
    }
}

/// The base URL, and the raw requests as they arrive.
pub fn serve(replies: Vec<Reply>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0");
    let Ok(listener) = listener else {
        return (String::new(), Arc::default());
    };
    let base = listener
        .local_addr()
        .map(|at| format!("http://{at}"))
        .unwrap_or_default();
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for reply in replies {
            let Ok((mut socket, _)) = listener.accept() else {
                return;
            };
            let mut raw = Vec::new();
            let mut chunk = [0u8; 4096];
            while let Ok(n) = socket.read(&mut chunk) {
                raw.extend_from_slice(&chunk[..n]);
                if n == 0 || complete(&raw) {
                    break;
                }
            }
            if let Ok(mut log) = log.lock() {
                log.push(String::from_utf8_lossy(&raw).into_owned());
            }
            let head = format!(
                "HTTP/1.1 {} X\r\nContent-Type: text/event-stream\r\nConnection: close\r\n{}\r\n",
                reply.status, reply.head
            );
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(&reply.body);
        }
    });
    (base, seen)
}

/// Whether headers and the announced body have all arrived.
fn complete(raw: &[u8]) -> bool {
    let text = String::from_utf8_lossy(raw);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    let want = head
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|n| n.trim().parse::<usize>().unwrap_or(0))
        })
        .unwrap_or(0);
    body.len() >= want
}

/// A server that answers every request at once, except one that contains
/// `stuck`: that one is accepted and never answered.
pub fn serve_but_stick(reply: &str) -> String {
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
        return String::new();
    };
    let base = listener
        .local_addr()
        .map(|at| format!("http://{at}"))
        .unwrap_or_default();
    let reply = reply.to_owned();
    std::thread::spawn(move || {
        while let Ok((mut socket, _)) = listener.accept() {
            let reply = reply.clone();
            std::thread::spawn(move || {
                let mut raw = Vec::new();
                let mut chunk = [0u8; 4096];
                while let Ok(n) = socket.read(&mut chunk) {
                    raw.extend_from_slice(&chunk[..n]);
                    if n == 0 || complete(&raw) {
                        break;
                    }
                }
                if String::from_utf8_lossy(&raw).contains("stuck") {
                    std::thread::sleep(std::time::Duration::from_secs(20));
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(400));
                let head = "HTTP/1.1 200 X\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(reply.as_bytes());
            });
        }
    });
    base
}

/// What a server that answers by content saw: each request, and the most
/// that were in flight at the same moment.
#[derive(Default)]
pub struct Traffic {
    pub bodies: Mutex<Vec<String>>,
    pub most_at_once: std::sync::atomic::AtomicUsize,
    now: std::sync::atomic::AtomicUsize,
}

/// A server that answers each request on its own thread with the first
/// reply whose marker its body contains (a marker of `""` matches all),
/// after `delay`, and counts how many requests were in flight together.
pub fn serve_by_content(
    replies: Vec<(&'static str, String)>,
    delay: std::time::Duration,
) -> (String, Arc<Traffic>) {
    use std::sync::atomic::Ordering::SeqCst;
    let traffic = Arc::new(Traffic::default());
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
        return (String::new(), traffic);
    };
    let base = listener
        .local_addr()
        .map(|at| format!("http://{at}"))
        .unwrap_or_default();
    let seen = traffic.clone();
    std::thread::spawn(move || {
        while let Ok((mut socket, _)) = listener.accept() {
            let (replies, traffic) = (replies.clone(), seen.clone());
            std::thread::spawn(move || {
                let mut raw = Vec::new();
                let mut chunk = [0u8; 4096];
                while let Ok(n) = socket.read(&mut chunk) {
                    raw.extend_from_slice(&chunk[..n]);
                    if n == 0 || complete(&raw) {
                        break;
                    }
                }
                let body = String::from_utf8_lossy(&raw).into_owned();
                let flying = traffic.now.fetch_add(1, SeqCst) + 1;
                traffic.most_at_once.fetch_max(flying, SeqCst);
                if let Ok(mut log) = traffic.bodies.lock() {
                    log.push(body.clone());
                }
                std::thread::sleep(delay);
                let reply = replies
                    .iter()
                    .find(|(marker, _)| body.contains(marker))
                    .map(|(_, reply)| reply.clone())
                    .unwrap_or_default();
                let head = "HTTP/1.1 200 X\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(reply.as_bytes());
                traffic.now.fetch_sub(1, SeqCst);
            });
        }
    });
    (base, traffic)
}

/// How a server that misbehaves does it, after it has read the request.
pub enum Odd {
    /// Never answers.
    Silent,
    /// Sends the head and this much of a body, then goes quiet.
    Stall(String),
    /// Sends a comment line every 40 ms for a long while: never idle, never
    /// finished.
    Drip,
    /// Sends this many bytes of comment lines at once.
    Huge(usize),
}

pub fn serve_odd(kind: Odd) -> String {
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
        return String::new();
    };
    let base = listener
        .local_addr()
        .map(|at| format!("http://{at}"))
        .unwrap_or_default();
    std::thread::spawn(move || {
        let Ok((mut socket, _)) = listener.accept() else {
            return;
        };
        let mut raw = Vec::new();
        let mut chunk = [0u8; 4096];
        while let Ok(n) = socket.read(&mut chunk) {
            raw.extend_from_slice(&chunk[..n]);
            if n == 0 || complete(&raw) {
                break;
            }
        }
        let head = "HTTP/1.1 200 X\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
        let long = std::time::Duration::from_secs(60);
        match kind {
            Odd::Silent => std::thread::sleep(long),
            Odd::Stall(prefix) => {
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(prefix.as_bytes());
                std::thread::sleep(long);
            }
            Odd::Drip => {
                let _ = socket.write_all(head.as_bytes());
                let end = std::time::Instant::now() + long;
                while std::time::Instant::now() < end {
                    if socket.write_all(b": still here\n").is_err() {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
            }
            Odd::Huge(bytes) => {
                let _ = socket.write_all(head.as_bytes());
                let line = b": padding padding padding padding padding padding\n";
                let mut sent = 0;
                while sent < bytes && socket.write_all(line).is_ok() {
                    sent += line.len();
                }
            }
        }
    });
    base
}
