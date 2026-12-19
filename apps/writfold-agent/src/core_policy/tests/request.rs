//! The model-request site (#454): one ledger line per request, with the
//! digest and length of the exact bytes, and a ledger that cannot be
//! written holds the request.
use super::*;

fn request(policy: &mut CorePolicy, bytes: &str) -> Verdict {
    policy.consult(Asked {
        site: Site::ModelRequest,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: Some(bytes),
    })
}

#[test]
fn a_request_is_recorded_as_the_digest_of_its_exact_bytes() -> TestResult {
    let (_dir, at) = kb("request-site")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let body = r#"{"input":[{"content":"go","role":"user"}]}"#;
    let out = request(&mut policy, body);
    assert_eq!(out.decision, Decision::Pass);
    let witness = super::super::request_site::witness(body);
    assert_eq!(out.record.as_deref(), Some(witness.as_str()));
    let path = ledger::path(&policy.ws, &policy.session).ok_or("no ledger path")?;
    let text = std::fs::read_to_string(path)?;
    assert!(
        text.contains("model-request") && text.contains(&witness),
        "{text}"
    );
    assert!(
        !text.contains("\"go\""),
        "the bytes themselves are not in the ledger"
    );
    assert_ne!(
        witness,
        super::super::request_site::witness(&format!("{body} "))
    );
    Ok(())
}
