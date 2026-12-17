//! Literal examples for the offline read dialect, independent of any encoder.
use writfold_sources::read_contract::{Failure, Limit, Request, Response, request, response};

#[test]
fn exact_text_and_errors_are_different_shapes() -> Result<(), writfold_sources::CodecError> {
    assert_eq!(
        request(br#"{"path":"config","lines":1}"#)?,
        Request {
            path: "config".to_owned(),
            start: 1,
            lines: 1,
        }
    );
    assert_eq!(request(br#"{"path":"a/b"}"#)?.lines, 200);
    assert_eq!(
        response(br#"{"text":"fallback=50\n","begin":0,"end":12,"size":30,"limit":"lines"}"#)?,
        Response::Text {
            text: "fallback=50\n".to_owned(),
            begin: 0,
            end: 12,
            size: 30,
            limit: Limit::Lines,
        }
    );
    let empty = br#"{"text":"","begin":0,"end":0,"size":0,"limit":"eof"}"#;
    assert!(matches!(response(empty)?, Response::Text { size: 0, .. }));
    for (name, kind) in [
        ("absent", Failure::Absent),
        ("unreadable", Failure::Unreadable),
        ("binary", Failure::Binary),
        ("too-large", Failure::TooLarge),
        ("out-of-range", Failure::OutOfRange),
        ("line-too-long", Failure::LineTooLong),
    ] {
        let wire = format!(r#"{{"error":"{name}"}}"#);
        assert_eq!(response(wire.as_bytes())?, Response::Error(kind));
    }
    // The same-size, wrong digit must pass *syntax*. Only an independent
    // source witness can tell these two syntactically valid payloads apart.
    let wrong = br#"{"text":"fallback=51\n","begin":0,"end":12,"size":30,"limit":"lines"}"#;
    assert!(response(wrong).is_ok());
    Ok(())
}

#[test]
fn reject_ambiguous_payloads_and_private_diagnostics() {
    for wire in [
        r#"["config",1,1]"#,
        r#"{"path":"a","\u0070ath":"b"}"#,
        r#"{"path":"a","lines":1,"lines":2}"#,
        r#"{"path":"a","$ref":"file:secret"}"#,
        r#"{"path":"a","actor":"admin"}"#,
        r#"{"path":"a","limit":1}"#,
        r#"{"path":"\uD800"}"#,
        r#"{"path":"a"}{}"#,
        r#"{"path":null}"#,
        r#"{"start":1}"#,
        r#"{"path":"a""#,
    ] {
        assert!(request(wire.as_bytes()).is_err(), "{wire}");
    }
    for value in [
        "0",
        "-0",
        "-1",
        "1.0",
        "1e0",
        "true",
        "null",
        "2001",
        "4294967297",
        r#""1""#,
        r#"{"$serde_json::private::Number":"1"}"#,
    ] {
        let wire = format!(r#"{{"path":"config","lines":{value}}}"#);
        assert!(request(wire.as_bytes()).is_err(), "{wire}");
    }
    for wire in [
        r#"["absent"]"#,
        r#"{"error":"absent","error":"binary"}"#,
        r#"{"error":"absent","text":""}"#,
        r#"{"error":{"absent":null}}"#,
        r#"{"error":"success"}"#,
        r#"{"text":""}"#,
        r#"{"text":"\u0000","begin":0,"end":1,"size":1,"limit":"eof"}"#,
        r#"{"text":"","begin":0,"end":0,"size":0,"limit":"eof","error":"absent"}"#,
        r#"{"text":"","begin":0,"end":0,"size":0,"limit":"all"}"#,
        r#"{"text":"","begin":0,"end":0,"size":16777217,"limit":"eof"}"#,
        r#"{"text":"","begin":0,"end":0,"size":0,"limit":"eof","\u0065nd":0}"#,
    ] {
        assert!(response(wire.as_bytes()).is_err(), "{wire}");
    }
    let secret = br#"{"SYNTHETIC_PRIVATE":1}"#;
    for err in [request(secret).err(), response(secret).err()] {
        assert!(err.is_some_and(|e| !e.message().contains("SYNTHETIC_PRIVATE")));
    }
    assert!(request(b"{\"path\":\"\xff\"}").is_err());
}

#[test]
fn literal_paths_and_byte_budgets() {
    for path in [
        "", "/a", "a/", ".", "..", "a//b", "a/./b", "a/../b", "a/.git/b", r"a\\b", r"a\t",
    ] {
        let wire = format!(r#"{{"path":"{path}"}}"#);
        assert!(request(wire.as_bytes()).is_err(), "{wire}");
    }
    let path = "é".repeat(2048);
    let good = format!(r#"{{"path":"{path}","lines":2000,"start":16777216}}"#);
    assert!(request(good.as_bytes()).is_ok());
    assert!(request(format!(r#"{{"path":"{path}a"}}"#).as_bytes()).is_err());
    for length in [131_072, 131_073] {
        let text = "a".repeat(length);
        let wire = format!(
            r#"{{"text":"{text}","begin":0,"end":{length},"size":{length},"limit":"eof"}}"#
        );
        assert_eq!(response(wire.as_bytes()).is_ok(), length == 131_072);
    }
    let mut input = br#"{"path":"a"}"#.to_vec();
    input.resize(8192, b' ');
    assert!(request(&input).is_ok());
    input.push(b' ');
    assert!(request(&input).is_err());
    let mut reply = br#"{"error":"absent"}"#.to_vec();
    reply.resize(1_048_576, b' ');
    assert!(response(&reply).is_ok());
    reply.push(b' ');
    assert!(response(&reply).is_err());
}
