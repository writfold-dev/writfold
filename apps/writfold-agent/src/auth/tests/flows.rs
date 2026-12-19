//! The browser flow, the device flow and refresh, against the fake issuer.
use super::TestResult;
use super::fake::{self, CODE, MINTED, REFRESH};
use crate::auth::credential::Credential;
use crate::auth::flow::{self, Failed, Hooks, Progress};
use crate::auth::oauth::Config;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const NOW: u64 = 1_000;

fn config(base: &str) -> Config {
    Config {
        issuer: base.to_owned(),
        client_id: "app_TEST".to_owned(),
    }
}

/// One GET to the callback; the status line.
fn get(redirect: &str, query: &str) -> String {
    let port = redirect
        .split(':')
        .nth(2)
        .and_then(|r| r.split('/').next())
        .unwrap_or("0");
    let Ok(mut socket) = TcpStream::connect(format!("127.0.0.1:{port}")) else {
        return "no connection".into();
    };
    let _ = write!(
        socket,
        "GET /auth/callback?{query} HTTP/1.1\r\nHost: x\r\n\r\n"
    );
    let mut text = String::new();
    let _ = socket.read_to_string(&mut text);
    text.lines().next().unwrap_or("").to_owned()
}

fn param(url: &str, name: &str) -> String {
    let query = url.split_once('?').map_or("", |(_, q)| q);
    let found = query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| *k == name);
    found
        .map(|(_, v)| v.replace("%3A", ":").replace("%2F", "/"))
        .unwrap_or_default()
}

/// Run the browser flow; `visit` plays the browser, given the address.
fn browser(
    issuer: &fake::Issuer,
    timeout: Duration,
    visit: impl Fn(String) + Send + Sync + 'static,
) -> Result<Credential, Failed> {
    let (cancel, shown) = (AtomicBool::new(false), Arc::new(Mutex::new(Vec::new())));
    let log = shown.clone();
    let mut say = move |p: Progress| {
        if let Ok(mut log) = log.lock() {
            log.push(p);
        }
    };
    let open = move |url: &str| {
        let url = url.to_owned();
        std::thread::sleep(Duration::from_millis(0));
        visit(url);
        true
    };
    let mut none = || None;
    let mut hooks = Hooks {
        say: &mut say,
        cancel: &cancel,
        open: &open,
        timeout,
        port: 0,
        poll: Duration::from_millis(5),
        paste: &mut none,
        now: NOW,
    };
    flow::browser(&config(&issuer.base), &mut hooks)
}

fn visit_later(
    query: impl Fn(&str) -> Vec<String> + Send + Sync + 'static,
) -> impl Fn(String) + Send + Sync {
    move |url: String| {
        let (redirect, state) = (param(&url, "redirect_uri"), param(&url, "state"));
        let queries = query(&state);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            for query in queries {
                let _ = get(&redirect, &query);
            }
        });
    }
}

#[test]
fn the_browser_flow_exchanges_the_code_with_pkce_and_stores_a_minted_key() -> TestResult {
    let issuer = fake::start(NOW + 3600)?;
    let done = browser(
        &issuer,
        Duration::from_secs(5),
        visit_later(|state| vec![format!("code={CODE}&state={state}")]),
    );
    let credential = done.map_err(|why| why.to_string())?;
    assert_eq!(credential.mode(), "chatgpt");
    assert_eq!(credential.key().reveal(), MINTED);
    let Credential::Chatgpt {
        refresh,
        expires_at,
        account,
        ..
    } = &credential
    else {
        return Err("not a ChatGPT sign-in".into());
    };
    assert_eq!(refresh.as_ref().map(|r| r.reveal()), Some(REFRESH));
    assert_eq!(
        (*expires_at, account.as_deref()),
        (NOW + 3600, Some("me@example.invalid"))
    );
    let sent = issuer.bodies("/oauth/token");
    assert!(
        sent[0].contains("code_verifier=") && sent[0].contains("client_id=app_TEST"),
        "{sent:?}"
    );
    assert!(
        sent[1].contains("requested_token=openai-api-key"),
        "{sent:?}"
    );
    Ok(())
}

#[test]
fn a_callback_with_the_wrong_state_is_refused_and_the_wait_goes_on() -> TestResult {
    let issuer = fake::start(NOW + 3600)?;
    let visit = visit_later(|state| {
        vec![
            format!("code=evil&state=forged{state}"),
            format!("code={CODE}&state={state}"),
        ]
    });
    let credential =
        browser(&issuer, Duration::from_secs(5), visit).map_err(|why| why.to_string())?;
    assert_eq!(credential.key().reveal(), MINTED);
    let codes: Vec<String> = issuer.bodies("/oauth/token");
    assert!(
        codes.iter().all(|body| !body.contains("evil")),
        "the forged code was used: {codes:?}"
    );
    Ok(())
}

#[test]
fn a_denial_a_timeout_and_a_refused_code_end_the_flow_with_no_credential() -> TestResult {
    let issuer = fake::start(NOW + 3600)?;
    let denied = browser(
        &issuer,
        Duration::from_secs(5),
        visit_later(|s| vec![format!("error=access_denied&state={s}")]),
    );
    assert_eq!(denied.err(), Some(Failed::Denied("access_denied".into())));
    let silent = browser(&issuer, Duration::from_millis(300), |_| {});
    assert_eq!(silent.err(), Some(Failed::Timeout));
    let wrong = browser(
        &issuer,
        Duration::from_secs(5),
        visit_later(|s| vec![format!("code=nope&state={s}")]),
    );
    assert!(matches!(wrong.err(), Some(Failed::Other(why)) if why.contains("invalid_grant")));
    assert!(
        issuer
            .bodies("/oauth/token")
            .iter()
            .all(|b| !b.contains("requested_token")),
        "a key was minted anyway"
    );
    Ok(())
}

#[test]
fn cancelling_ends_the_wait_and_a_pasted_address_stands_in_for_the_browser() -> TestResult {
    let issuer = fake::start(NOW + 3600)?;
    let (cancel, mut say) = (AtomicBool::new(true), |_: Progress| {});
    let mut none = || None;
    let mut hooks = Hooks {
        say: &mut say,
        cancel: &cancel,
        open: &|_| false,
        timeout: Duration::from_secs(5),
        port: 0,
        poll: Duration::from_millis(5),
        paste: &mut none,
        now: NOW,
    };
    assert_eq!(
        flow::browser(&config(&issuer.base), &mut hooks).err(),
        Some(Failed::Cancelled)
    );
    let url = Arc::new(Mutex::new(String::new()));
    let seen = url.clone();
    let cancel = AtomicBool::new(false);
    let mut say = move |p: Progress| {
        if let (Progress::Url { url, .. }, Ok(mut seen)) = (p, seen.lock()) {
            *seen = url;
        }
    };
    let again = url.clone();
    let mut paste = move || {
        let url = again.lock().map(|u| u.clone()).unwrap_or_default();
        (!url.is_empty()).then(|| {
            format!(
                "http://localhost:1455/auth/callback?code={CODE}&state={}",
                param(&url, "state")
            )
        })
    };
    let mut hooks = Hooks {
        say: &mut say,
        cancel: &cancel,
        open: &|_| false,
        timeout: Duration::from_secs(5),
        port: 0,
        poll: Duration::from_millis(5),
        paste: &mut paste,
        now: NOW,
    };
    let done = flow::browser(&config(&issuer.base), &mut hooks).map_err(|why| why.to_string())?;
    assert_eq!(done.key().reveal(), MINTED);
    Ok(())
}

#[test]
fn the_device_flow_polls_until_the_code_is_entered_then_exchanges_it() -> TestResult {
    let issuer = fake::start(NOW + 3600)?;
    let shown = Arc::new(Mutex::new(Vec::new()));
    let log = shown.clone();
    let mut say = move |p: Progress| {
        if let Ok(mut log) = log.lock() {
            log.push(p);
        }
    };
    let (cancel, mut none) = (AtomicBool::new(false), || None);
    let mut hooks = Hooks {
        say: &mut say,
        cancel: &cancel,
        open: &|_| false,
        timeout: Duration::from_secs(10),
        port: 0,
        poll: Duration::from_millis(5),
        paste: &mut none,
        now: NOW,
    };
    let done = flow::device(&config(&issuer.base), &mut hooks).map_err(|why| why.to_string())?;
    assert_eq!(done.key().reveal(), MINTED);
    let told = shown.lock().map(|s| s.clone()).unwrap_or_default();
    assert!(
        matches!(&told[0], Progress::Code { code, .. } if code == "ABCD-1234"),
        "{told:?}"
    );
    assert_eq!(issuer.bodies("/api/accounts/deviceauth/token").len(), 3);
    assert!(issuer.bodies("/oauth/token")[0].contains("deviceauth%2Fcallback"));
    Ok(())
}

#[test]
fn refresh_renews_the_tokens_keeps_the_old_refresh_token_and_mints_again() -> TestResult {
    let issuer = fake::start(NOW + 3600)?;
    let old = browser(
        &issuer,
        Duration::from_secs(5),
        visit_later(|s| vec![format!("code={CODE}&state={s}")]),
    )
    .map_err(|why| why.to_string())?;
    let renewed =
        flow::refresh(&config(&issuer.base), &old, NOW + 10).map_err(|why| why.to_string())?;
    let Credential::Chatgpt {
        refresh,
        expires_at,
        ..
    } = &renewed
    else {
        return Err("not a ChatGPT sign-in".into());
    };
    assert_eq!(refresh.as_ref().map(|r| r.reveal()), Some(REFRESH));
    assert_eq!(*expires_at, NOW + 3600 + 7200);
    assert!(
        issuer
            .bodies("/oauth/token")
            .iter()
            .any(|b| b.contains("grant_type=refresh_token") && b.contains(REFRESH))
    );
    Ok(())
}
