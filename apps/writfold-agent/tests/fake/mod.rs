//! A fake Responses API for the tests that drive a whole session.
#![allow(dead_code, reason = "each test uses what it needs")]
use std::{
    io::{Read, Write},
    net::TcpListener,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub type Seen = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

pub fn serve(streams: Vec<String>) -> TestResult<(String, Seen)> {
    serve_with(streams, || {})
}

/// The same, with `first` done before the first answer.
pub fn serve_with(
    streams: Vec<String>,
    first: impl FnOnce() + Send + 'static,
) -> TestResult<(String, Seen)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let seen = Seen::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        let mut first = Some(first);
        for stream in streams {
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
            if let Some(first) = first.take() {
                first();
            }
            let head =
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
            let answer = format!("{head}{stream}");
            if socket.write_all(answer.as_bytes()).is_err() {
                return;
            }
        }
    });
    Ok((base, seen))
}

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

fn stream(events: &[serde_json::Value]) -> String {
    (events.iter())
        .map(|data| {
            let kind = data["type"].as_str().unwrap_or_default();
            format!("event: {kind}\ndata: {data}\n\n")
        })
        .collect()
}

fn completed() -> serde_json::Value {
    serde_json::json!({"type": "response.completed", "response": {"id": "r",
        "status": "completed",
        "usage": {"input_tokens": 2, "output_tokens": 1, "total_tokens": 3}}})
}

pub fn calls(name: &str, arguments: &str) -> String {
    let item = serde_json::json!({"type": "function_call", "id": "fc", "call_id": "c",
        "name": name, "arguments": arguments});
    stream(&[
        serde_json::json!({"type": "response.created",
            "response": {"id": "r", "status": "in_progress"}}),
        serde_json::json!({"type": "response.output_item.added", "output_index": 0,
            "item": {"type": "function_call", "id": "fc", "call_id": "c",
                     "name": name, "arguments": ""}}),
        serde_json::json!({"type": "response.function_call_arguments.done",
            "item_id": "fc", "output_index": 0, "arguments": arguments}),
        serde_json::json!({"type": "response.output_item.done", "output_index": 0,
            "item": item}),
        completed(),
    ])
}

pub fn done() -> String {
    stream(&[
        serde_json::json!({"type": "response.created",
            "response": {"id": "r", "status": "in_progress"}}),
        serde_json::json!({"type": "response.output_text.delta", "item_id": "m",
            "output_index": 0, "content_index": 0, "delta": "Done."}),
        completed(),
    ])
}
