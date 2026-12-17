//! Independent literals, including byte stops that must not split a line.
use writfold_sources::read_contract::{
    Failure, Limit, Response, encode_failure, project, response,
};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;
const ONE: &[u8] = br#"{"path":"x","lines":1}"#;
const ALL: &[u8] = br#"{"path":"x"}"#;

#[test]
fn byte_offsets_preserve_line_endings_and_omissions() -> Result {
    let source = "α\r\n\nb\rc\n末".as_bytes();
    for (start, lines, want) in [
        (
            1,
            1,
            r#"{"text":"α\r\n","begin":0,"end":4,"size":12,"limit":"lines"}"#,
        ),
        (
            2,
            2,
            r#"{"text":"\nb\rc\n","begin":4,"end":9,"size":12,"limit":"lines"}"#,
        ),
        (
            4,
            1,
            r#"{"text":"末","begin":9,"end":12,"size":12,"limit":"eof"}"#,
        ),
        (5, 1, r#"{"error":"out-of-range"}"#),
    ] {
        let input = format!(r#"{{"path":"x","start":{start},"lines":{lines}}}"#);
        assert_eq!(project(input.as_bytes(), source)?, want.as_bytes());
    }
    assert_eq!(
        project(ONE, b"")?,
        br#"{"text":"","begin":0,"end":0,"size":0,"limit":"eof"}"#
    );
    for data in [b"".as_slice(), b"x\n", b"\n", b"x"] {
        assert_eq!(
            project(br#"{"path":"x","start":2}"#, data)?,
            br#"{"error":"out-of-range"}"#
        );
    }
    assert!(project(br#"{"path":"../x"}"#, b"ok").is_err());
    Ok(())
}

#[test]
fn a_byte_stop_returns_whole_lines_and_eof_wins_on_an_exact_fit() -> Result {
    let mut data = vec![b'a'; 131_071];
    data.push(b'\n');
    let exact = response(&project(ONE, &data)?)?;
    assert!(matches!(
        exact,
        Response::Text {
            end: 131_072,
            limit: Limit::Eof,
            ..
        }
    ));
    data.extend_from_slice(b"x");
    for (input, limit) in [(ONE, Limit::Lines), (ALL, Limit::Bytes)] {
        assert_eq!(
            response(&project(input, &data)?)?,
            Response::Text {
                text: format!("{}\n", "a".repeat(131_071)),
                begin: 0,
                end: 131_072,
                size: 131_073,
                limit,
            }
        );
    }
    let mut oversized = vec![b'x'; 131_073];
    assert_eq!(project(ALL, &oversized)?, br#"{"error":"line-too-long"}"#);
    oversized.splice(0..0, *b"a\n");
    assert_eq!(
        project(ALL, &oversized)?,
        br#"{"text":"a\n","begin":0,"end":2,"size":131075,"limit":"bytes"}"#
    );
    let escaped = vec![1; 131_072];
    let wire = project(ALL, &escaped)?;
    assert!(wire.len() > 6 * 131_072 && wire.len() <= 1_048_576);
    assert!(matches!(response(&wire)?, Response::Text {text, ..} if text.as_bytes() == escaped));
    Ok(())
}

// Build an index of all line starts directly from raw LF positions. Do not
// call the production scanner or response parser to predict an answer.
fn check_windows(text: &str) -> Result {
    let mut starts = vec![0];
    for (at, byte) in text.bytes().enumerate() {
        if byte == b'\n' && at + 1 < text.len() {
            starts.push(at + 1);
        }
    }
    for i in 0..=starts.len() {
        for count in 1..=3 {
            let input = format!(r#"{{"path":"x","start":{},"lines":{count}}}"#, i + 1);
            let raw = project(input.as_bytes(), text.as_bytes())?;
            let actual: serde_json::Value = serde_json::from_slice(&raw)?;
            let expected = if let Some(&begin) = starts.get(i) {
                let end = starts.get(i + count).copied().unwrap_or(text.len());
                let limit = if end == text.len() { "eof" } else { "lines" };
                let slice = text.get(begin..end).ok_or("fixture boundary")?;
                serde_json::json!({"text":slice,"begin":begin,"end":end,"size":text.len(),"limit":limit})
            } else {
                serde_json::json!({"error":"out-of-range"})
            };
            assert_eq!(actual, expected, "{text:?} {input}");
        }
    }
    Ok(())
}

#[test]
fn every_short_mix_of_cr_lf_ascii_and_utf8() -> Result {
    let mut layer = vec![String::new()];
    for _ in 0..=5 {
        let mut next = Vec::new();
        for text in layer {
            check_windows(&text)?;
            for suffix in ['\r', '\n', 'x', '末'] {
                next.push(format!("{text}{suffix}"));
            }
        }
        layer = next;
    }
    Ok(())
}

#[test]
fn invalid_or_oversized_suffix_cannot_look_like_a_normal_excerpt() -> Result {
    for data in [b"ok\n\0", b"ok\n\xff"] {
        assert_eq!(project(ONE, data)?, br#"{"error":"binary"}"#);
    }
    let mut huge = vec![b'\n'; 16_777_216];
    assert!(matches!(
        response(&project(ALL, &huge)?)?,
        Response::Text {
            end: 200,
            size: 16_777_216,
            limit: Limit::Lines,
            ..
        }
    ));
    huge.push(b'\n');
    assert_eq!(project(ONE, &huge)?, br#"{"error":"too-large"}"#);
    assert_eq!(encode_failure(Failure::Absent)?, br#"{"error":"absent"}"#);
    assert_eq!(
        encode_failure(Failure::Unreadable)?,
        br#"{"error":"unreadable"}"#
    );
    Ok(())
}
