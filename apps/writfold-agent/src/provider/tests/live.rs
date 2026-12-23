//! Words are painted as they arrive and the reply is unchanged (#454): the
//! painted text equals the reply's text however the stream is chunked, and
//! on a stream that drips, words are seen before the response ends.
use super::*;
use crate::provider::{
    Adapter, Endpoint, Heard, Secret, live::Tap, sse::Sse, wire::responses::Reader,
};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, mpsc};
use writfold_harness::{
    id::AgentId,
    port::{Model, ModelStep},
};

fn painted(stream: &str, split: usize) -> (String, String) {
    let said = Arc::new(Mutex::new(String::new()));
    let sink = said.clone();
    let mut tap = Tap::new(
        Some(Arc::new(move |_, heard: Heard<'_>| {
            let Heard::Words(words) = heard else {
                return;
            };
            if let Ok(mut all) = sink.lock() {
                all.push_str(words);
            }
        })),
        AgentId::MAIN,
        crate::providers::wire::Wire::Responses,
    );
    let (mut parser, mut reader) = (Sse::default(), Reader::default());
    for piece in stream.as_bytes().chunks(split) {
        tap.bytes(piece);
        for frame in parser.feed(piece) {
            reader.frame(&frame);
        }
    }
    let text = reader.finish(None).map(|r| r.text).unwrap_or_default();
    let painted = said.lock().map(|all| all.clone()).unwrap_or_default();
    (painted, text)
}

#[test]
fn the_painted_words_equal_the_reply_text_split_anywhere() {
    for stream in [TEXT, CALL] {
        for split in [1, 2, 3, 5, 7, 64, stream.len()] {
            let (painted, text) = painted(stream, split);
            assert_eq!(painted, text, "split {split}");
            assert!(!text.is_empty());
        }
    }
    // Every split point of the one with a two-byte letter in it.
    let bytes = TEXT.as_bytes();
    for at in 0..=bytes.len() {
        let said = Arc::new(Mutex::new(String::new()));
        let sink = said.clone();
        let mut tap = Tap::new(
            Some(Arc::new(move |_, heard: Heard<'_>| {
                let Heard::Words(words) = heard else {
                    return;
                };
                if let Ok(mut all) = sink.lock() {
                    all.push_str(words);
                }
            })),
            AgentId::MAIN,
            crate::providers::wire::Wire::Responses,
        );
        tap.bytes(&bytes[..at]);
        tap.bytes(&bytes[at..]);
        let tap_text = said.lock().map(|all| all.clone()).unwrap_or_default();
        assert_eq!(tap_text, "Café is open.", "split at {at}");
    }
}

#[test]
fn words_after_the_end_of_a_response_are_not_painted() {
    let after = format!(
        "{TEXT}event: response.output_text.delta\ndata: {}\n\n",
        r#"{"type":"response.output_text.delta","delta":"LATE"}"#
    );
    let (painted, text) = painted(&after, 11);
    assert_eq!(
        (painted.as_str(), text.as_str()),
        ("Café is open.", "Café is open.")
    );
}

/// A server that sends the stream up to its second word, waits for the
/// test, then sends the rest.
fn serve_in_two(first: String, rest: String) -> (String, mpsc::Sender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|_| std::process::abort());
    let base = listener
        .local_addr()
        .map(|at| format!("http://{at}"))
        .unwrap_or_default();
    let (go, wait) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let Ok((mut socket, _)) = listener.accept() else {
            return;
        };
        let (mut raw, mut chunk) = (Vec::new(), [0u8; 4096]);
        while let Ok(n) = socket.read(&mut chunk) {
            raw.extend_from_slice(&chunk[..n]);
            if n == 0 || raw.windows(4).any(|w| w == b"\r\n\r\n") && raw.ends_with(b"}") {
                break;
            }
        }
        let head = "HTTP/1.1 200 X\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
        let _ = socket.write_all(head.as_bytes());
        let _ = socket.write_all(first.as_bytes());
        let _ = socket.flush();
        let _ = wait.recv_timeout(std::time::Duration::from_secs(20));
        let _ = socket.write_all(rest.as_bytes());
    });
    (base, go)
}

#[test]
fn a_drip_paints_words_before_the_response_ends_and_the_step_is_one_text() {
    let at = TEXT.find("event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"item_id\":\"msg_1\",\"output_index\":0,\"content_index\":0,\"delta\":\"is open.\"")
        .unwrap_or(TEXT.len());
    let (first, rest) = TEXT.split_at(at);
    let (base, go) = serve_in_two(first.to_owned(), rest.to_owned());
    let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    let mut model = Adapter::new(Endpoint::new(base, key), "test-model".into());
    let (words, seen) = mpsc::channel::<String>();
    let words = Mutex::new(words);
    model.set_live(Arc::new(move |_, heard| {
        let Heard::Words(text) = heard else {
            return;
        };
        if let Ok(tx) = words.lock() {
            let _ = tx.send(text.to_owned());
        }
    }));
    let worker = std::thread::spawn(move || {
        let released = vec![writfold_harness::event::Released::Prompt { text: "hi".into() }];
        model.next(AgentId::MAIN, &released)
    });
    let early = seen.recv_timeout(std::time::Duration::from_secs(10));
    assert_eq!(early.as_deref(), Ok("Café "), "words arrive before the end");
    assert!(!worker.is_finished(), "the response has not ended yet");
    let _ = go.send(());
    let steps = worker.join().unwrap_or_default();
    let texts: Vec<_> = steps
        .iter()
        .filter_map(|s| match s {
            ModelStep::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["Café is open."], "the engine gets one text step");
    let rest: String = seen.try_iter().collect();
    assert_eq!(format!("Café {rest}"), "Café is open.");
}
