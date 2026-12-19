//! A server on this machine that plays recorded responses, one per
//! connection, and keeps what it was sent.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

pub fn ok(body: &str) -> Reply {
    Reply {
        status: 200,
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
                "HTTP/1.1 {} X\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
                reply.status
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
