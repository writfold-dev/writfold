//! What each answer to the check comes to, from a server on this machine.
use super::*;
use crate::{provider::Secret, providers::OPENAI};
use std::io::{Read, Write};
use std::net::TcpListener;

const KEY: &str = "sk-test-CHECK-SENTINEL-0123456789";

/// One answer of `status` with `body`, and where it is.
fn server(status: &str, body: String) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    std::thread::spawn(move || -> std::io::Result<()> {
        let (mut stream, _) = listener.accept()?;
        let mut asked = [0_u8; 4_096];
        if stream.read(&mut asked)? > 0 {
            stream.write_all(head.as_bytes())?;
            stream.write_all(body.as_bytes())?;
        }
        Ok(())
    });
    Ok(base)
}

fn asked(status: &str, body: &str) -> Result<Checked, String> {
    let base = server(status, body.to_owned()).map_err(|why| why.to_string())?;
    let held = Held::of(&OPENAI, Secret::new(KEY.to_owned())?, false, Some(&base));
    Ok(check(&held, &base, PATIENCE, OPENAI.scope_codes))
}

/// A restricted key without `api.model.read` gets 403 from `GET /v1/models`
/// and may still make responses: "If `GET /v1/models` returns `403` because
/// `api.model.read` is missing, you may still have access to the model."
/// <https://developers.openai.com/api/docs/guides/rate-limits>, read
/// 23 December 2026.
#[test]
fn a_403_is_not_a_refused_key_and_says_what_the_provider_said_without_it() -> Result<(), String> {
    let body =
        format!("{{\"error\":{{\"message\":\"Missing scopes: api.model.read\\n for {KEY}\"}}}}");
    assert_eq!(
        asked("403 Forbidden", &body)?,
        Checked::Forbidden {
            code: 403,
            said: "Missing scopes: api.model.read for …".to_owned()
        }
    );
    // A 401 asks only under a code of the row's.
    let scope = r#"{"error":{"code":"missing_scope","message":"Missing scopes: x"}}"#;
    assert_eq!(
        asked("401 Unauthorized", scope)?,
        Checked::Forbidden {
            code: 401,
            said: "Missing scopes: x".to_owned()
        }
    );
    let wrong = r#"{"error":{"code":"invalid_api_key","message":"no"}}"#;
    assert_eq!(asked("401 Unauthorized", wrong)?, Checked::Refused(401));
    assert_eq!(asked("401 Unauthorized", "{}")?, Checked::Refused(401));
    assert_eq!(
        asked("500 Oops", "{}")?,
        Checked::Silent("status 500".to_owned())
    );
    assert_eq!(
        asked("200 OK", "{\"data\":[{\"id\":\"m\"}]}")?,
        Checked::Models(vec!["m".to_owned()])
    );
    Ok(())
}

#[test]
fn a_key_is_not_sent_elsewhere_and_that_is_no_silence() -> Result<(), String> {
    let held = Held::of(&OPENAI, Secret::new(KEY.to_owned())?, false, None);
    let elsewhere = check(&held, "https://elsewhere.invalid/v1", PATIENCE, &[]);
    assert!(matches!(elsewhere, Checked::Unsent(_)), "{elsewhere:?}");
    Ok(())
}
