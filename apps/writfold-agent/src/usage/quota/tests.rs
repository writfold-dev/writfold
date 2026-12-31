//! Unit and loopback HTTP tests for Kimi Code (`/usages`) and Z.ai GLM Coding
//! Plan (`/api/monitor/usage/quota/limit`) remaining-quota queries (#1122, #1123).
use super::*;
use crate::provider::Secret;
use crate::providers::{KIMI, OPENAI, ZAI, key::Held};
use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

type TestResult = Result<(), String>;

const KEY: &str = "sk-quota-SENTINEL-9876543210";

fn serve_once(status: &str, body: &str) -> Result<(String, mpsc::Receiver<String>), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let (tx, rx) = mpsc::channel();
    let status = status.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]).into_owned();
        let _ = tx.send(req);
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(resp.as_bytes());
    });
    Ok((format!("http://{addr}"), rx))
}

#[test]
fn kimi_usages_parses_month_and_five_hour_windows_and_checks_user_agent() -> TestResult {
    let body = json!({
        "usage": {
            "limit": "100",
            "used": "9",
            "remaining": "91",
            "resetTime": "2026-01-08T06:00:00Z"
        },
        "limits": [
            {
                "window": { "duration": 5, "timeUnit": "TIME_UNIT_HOUR" },
                "detail": { "limit": "100", "remaining": "72", "resetTime": "2026-12-23T16:15:00Z" }
            }
        ]
    })
    .to_string();
    let (origin, rx) = serve_once("200 OK", &body)?;
    let base = format!("{origin}/coding/v1");
    let held = Held::at(Secret::new(KEY.into())?, &[&base]);
    let outcome = fetch(&KIMI, &held, &base, false, true);
    let QuotaOutcome::Stated {
        windows,
        source,
        undocumented,
    } = outcome
    else {
        return Err(format!("expected Stated, got {outcome:?}"));
    };
    assert!(undocumented);
    assert!(source.contains("Kimi Code"), "{source}");
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].name, "month");
    assert_eq!(window_left_percent(&windows[0]), Some(91));
    assert_eq!(windows[1].name, "5 hours");
    assert_eq!(window_left_percent(&windows[1]), Some(72));

    let login_rows = to_login_windows(&windows, 0);
    assert_eq!(login_rows.len(), 2);
    assert_eq!(login_rows[0].label, "month");
    assert_eq!(login_rows[0].left, 91);
    assert!(login_rows[0].resets.is_some());

    let req = rx.recv().map_err(|e| e.to_string())?;
    assert!(req.starts_with("GET /coding/v1/usages "), "{req}");
    let lower = req.to_ascii_lowercase();
    assert!(
        lower.contains(&format!(
            "user-agent: {}",
            crate::AGENT.to_ascii_lowercase()
        )),
        "{req}"
    );
    assert!(req.contains(&format!("Bearer {KEY}")), "{req}");
    Ok(())
}

#[test]
fn zai_quota_runs_only_for_plan_keys_and_never_pay_as_you_go() -> TestResult {
    let body = json!({
        "data": {
            "limits": [
                {
                    "type": "TOKENS_LIMIT",
                    "unit": 3,
                    "number": 5,
                    "percentage": 28,
                    "nextResetTime": 1_766_500_000_000_u64
                },
                {
                    "type": "TIME_LIMIT",
                    "percentage": 15
                }
            ]
        }
    })
    .to_string();
    let (origin, rx) = serve_once("200 OK", &body)?;
    let payg_base = format!("{origin}/api/paas/v4");
    let plan_base = format!("{origin}/api/coding/paas/v4");
    let held = Held::at(Secret::new(KEY.into())?, &[&origin]);

    // Pay-as-you-go NEVER hits the undocumented quota endpoint.
    let payg = fetch(&ZAI, &held, &payg_base, false, true);
    assert!(matches!(payg, QuotaOutcome::Unavailable { .. }));
    assert!(rx.try_recv().is_err(), "payg should make no request");

    // Plan key hits `/api/monitor/usage/quota/limit` with Writfold User-Agent.
    let plan = fetch(&ZAI, &held, &plan_base, true, true);
    let QuotaOutcome::Stated {
        windows,
        undocumented,
        ..
    } = plan
    else {
        return Err(format!("expected Stated, got {plan:?}"));
    };
    assert!(undocumented);
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].name, "5 hours");
    assert_eq!(window_left_percent(&windows[0]), Some(72));
    assert_eq!(windows[1].name, "weekly");
    assert_eq!(window_left_percent(&windows[1]), Some(85));

    let req = rx.recv().map_err(|e| e.to_string())?;
    assert!(
        req.starts_with("GET /api/monitor/usage/quota/limit "),
        "{req}"
    );
    assert!(
        req.to_ascii_lowercase().contains(&format!(
            "user-agent: {}",
            crate::AGENT.to_ascii_lowercase()
        )),
        "{req}"
    );
    Ok(())
}

#[test]
fn ask_disabled_or_unreadable_json_never_guesses_and_returns_page() -> TestResult {
    let (origin, rx) = serve_once("200 OK", "not json at all")?;
    let base = format!("{origin}/coding/v1");
    let held = Held::at(Secret::new(KEY.into())?, &[&base]);

    let off = fetch(&KIMI, &held, &base, false, false);
    assert!(matches!(off, QuotaOutcome::Unavailable { .. }));
    assert!(rx.try_recv().is_err(), "ask=false must make no request");

    let bad = fetch(&KIMI, &held, &base, false, true);
    match bad {
        QuotaOutcome::Unavailable { page, .. } => {
            assert_eq!(page, crate::providers::KIMI_CONSOLE);
        }
        other => return Err(format!("expected Unavailable, got {other:?}")),
    }

    assert!(endpoint_url(&OPENAI, OPENAI.base, false).is_none());
    assert!(endpoint_url(&ZAI, ZAI.base, false).is_none());
    assert!(endpoint_url(&ZAI, crate::providers::ZAI_BASE_PLAN, true).is_some());
    Ok(())
}
