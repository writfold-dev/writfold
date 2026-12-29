use super::{Kind, Statement, bytes, parse};

fn sample() -> Statement {
    Statement {
        kind: Kind::Waived,
        obligation: "unit".into(),
        run: "run-1".into(),
        subject: "demo".into(),
        commit: Some("abc".into()),
        content: "sha256:00".into(),
        form: Some(2),
        definition: "sha256:11".into(),
        text: "flaky on this host; CI covers it".into(),
        by: "owner".into(),
        session: None,
        recorded: "2026-11-11T00:00:00Z".into(),
        seq: 1,
        saw: Some(Vec::new()),
        author: None,
    }
}

#[test]
fn a_session_is_kept_and_absent_keeps_the_bytes() -> Result<(), String> {
    let plain = String::from_utf8(bytes(&sample())).map_err(|e| e.to_string())?;
    assert!(!plain.contains("\"session\""));
    let mut s = sample();
    s.session = Some("3f9c-a".into());
    let text = String::from_utf8(bytes(&s)).map_err(|e| e.to_string())?;
    let back = parse(&text, "run-1", "unit-x.json")?;
    assert_eq!(back.session.as_deref(), Some("3f9c-a"));
    Ok(())
}

#[test]
fn statements_round_trip_and_edits_are_invalid() -> Result<(), String> {
    let text = String::from_utf8(bytes(&sample())).map_err(|e| e.to_string())?;
    let back = parse(&text, "run-1", "unit-x.json")?;
    assert_eq!(
        (back.kind, back.text.as_str()),
        (Kind::Waived, sample().text.as_str())
    );
    assert!(
        parse(
            &text.replace("\"waived\"", "\"attested\""),
            "run-1",
            "unit-x.json"
        )
        .is_err()
    );
    assert!(parse(&text, "run-2", "unit-x.json").is_err());
    assert!(parse(&text, "run-1", "lint-x.json").is_err());
    Ok(())
}
