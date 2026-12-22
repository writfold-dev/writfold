//! The browser sign-in and refresh, against the fake issuer.
use super::TestResult;
use super::fake::{self, ACCESS, ISSUED, REFRESH, TOKEN, param};
use crate::auth::credential::{Client, Credential};
use crate::auth::flow::{self, Failed, Hooks, Known, Progress};
use crate::auth::oauth::{Config, PLAN};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

const NOW: u64 = 1_000;
const HOST: &str = "urn:uuid:test";

fn config(base: &str) -> Config {
    Config {
        issuer: base.to_owned(),
    }
}

fn known(client: Option<Client>) -> Known {
    Known {
        host: HOST.into(),
        client,
    }
}

/// One GET, no redirect followed: the whole answer.
fn get(url: &str) -> String {
    let rest = url.strip_prefix("http://").unwrap_or(url);
    let (at, path) = rest.split_once('/').unwrap_or((rest, ""));
    let Ok(mut socket) = TcpStream::connect(at) else {
        return "no connection".into();
    };
    let _ = write!(socket, "GET /{path} HTTP/1.1\r\nHost: x\r\n\r\n");
    let mut text = String::new();
    let _ = socket.read_to_string(&mut text);
    text
}

fn location(answer: &str) -> String {
    let line = answer.lines().find_map(|l| l.strip_prefix("Location: "));
    line.unwrap_or("").to_owned()
}

/// A browser: follow every redirect, as a click does.
fn click(url: &str) {
    let mut at = url.to_owned();
    for _ in 0..5 {
        at = location(&get(&at));
        if at.is_empty() {
            return;
        }
    }
}

/// Run the browser flow; `visit` plays the browser, given the address.
fn browser(
    issuer: &fake::Issuer,
    known: &Known,
    timeout: Duration,
    visit: impl Fn(String) + Send + Sync + Clone + 'static,
) -> Result<Credential, Failed> {
    let cancel = AtomicBool::new(false);
    let open = move |url: &str| {
        let (url, visit) = (url.to_owned(), visit.clone());
        std::thread::spawn(move || visit(url));
        true
    };
    let (mut say, mut none) = (|_: Progress| {}, || None);
    let mut hooks = Hooks {
        say: &mut say,
        cancel: &cancel,
        open: &open,
        timeout,
        port: 0,
        paste: &mut none,
        now: NOW,
    };
    flow::browser(&config(&issuer.base), known, &mut hooks)
}

fn signed_in(issuer: &fake::Issuer, before: &Known) -> Result<Credential, Failed> {
    browser(issuer, before, Duration::from_secs(5), |url| click(&url))
}

fn client(credential: &Credential) -> Result<Client, String> {
    match credential {
        Credential::Chatgpt { client, .. } => Ok(client.clone()),
        Credential::ApiKey { .. } => Err("not a ChatGPT sign-in".into()),
    }
}

#[test]
fn a_first_sign_in_registers_this_machine_and_the_next_one_reuses_it() -> TestResult {
    let issuer = fake::start()?;
    let first = signed_in(&issuer, &known(None)).map_err(|why| why.to_string())?;
    assert_eq!(first.key().reveal(), ACCESS);
    let registered = client(&first)?;
    assert_eq!(
        (registered.id.as_str(), registered.subject.as_str()),
        (ISSUED, "user-1")
    );
    assert!(registered.plan);
    let Credential::Chatgpt {
        refresh,
        expires_at,
        ..
    } = &first
    else {
        return Err("not a ChatGPT sign-in".into());
    };
    assert_eq!(refresh.as_ref().map(|r| r.reveal()), Some(REFRESH));
    assert_eq!(*expires_at, NOW + 3600);

    let asked = &issuer.bodies("/api/accounts/authorize")[0];
    assert_eq!(param(asked, "client_id"), "dynamic_agent_client");
    assert_eq!(param(asked, "agent_name_hint"), "Writfold");
    assert_eq!(param(asked, "ext_agent_host_id"), HOST);
    assert_eq!(param(asked, "resource"), "https://api.openai.com/v1");
    assert!(param(asked, "scope").contains(PLAN) && !asked.contains("prompt="));
    assert!(param(asked, "redirect_uri").starts_with("http://127.0.0.1:"));
    let sent = &issuer.bodies(TOKEN)[0];
    assert!(sent.contains(&format!("client_id={ISSUED}")), "{sent}");
    assert!(sent.contains("code_verifier=") && !sent.contains("dynamic_agent_client"));

    signed_in(&issuer, &known(Some(registered))).map_err(|why| why.to_string())?;
    let again = &issuer.bodies("/api/accounts/authorize")[1];
    assert_eq!(param(again, "client_id"), ISSUED);
    assert!(!again.contains("agent_name_hint"), "{again}");
    assert_ne!(param(again, "nonce"), param(asked, "nonce"));
    Ok(())
}

#[test]
fn the_short_link_leads_to_the_issuer() -> TestResult {
    let issuer = fake::start()?;
    let cancel = AtomicBool::new(false);
    let mut say = |Progress::Url { link, url, opened }: Progress| {
        assert!(!opened && link.len() < 40 && url.len() > 200, "{link}");
        std::thread::spawn(move || click(&link));
    };
    let mut none = || None;
    let mut hooks = Hooks {
        say: &mut say,
        cancel: &cancel,
        open: &|_| false,
        timeout: Duration::from_secs(5),
        port: 0,
        paste: &mut none,
        now: NOW,
    };
    let done = flow::browser(&config(&issuer.base), &known(None), &mut hooks);
    assert_eq!(done.map_err(|why| why.to_string())?.key().reveal(), ACCESS);
    Ok(())
}

#[test]
fn an_answer_with_a_forged_state_or_issuer_is_refused_and_the_wait_goes_on() -> TestResult {
    let issuer = fake::start()?;
    let done = browser(&issuer, &known(None), Duration::from_secs(5), |url| {
        let (back, state) = (param(&url, "redirect_uri"), param(&url, "state"));
        for forged in [
            format!("{back}?code=evil&client_id=x&state=no{state}"),
            format!("{back}?code=evil&client_id=x&state={state}&iss=https://evil.invalid"),
        ] {
            assert!(get(&forged).starts_with("HTTP/1.1 400"));
        }
        click(&url);
    });
    done.map_err(|why| why.to_string())?;
    let sent = issuer.bodies(TOKEN);
    assert!(sent.iter().all(|body| !body.contains("evil")), "{sent:?}");
    Ok(())
}

#[test]
fn a_denial_a_timeout_and_a_token_that_is_not_ours_leave_no_credential() -> TestResult {
    let issuer = fake::start()?;
    let denied = browser(&issuer, &known(None), Duration::from_secs(5), |url| {
        let (back, state) = (param(&url, "redirect_uri"), param(&url, "state"));
        get(&format!("{back}?error=access_denied&state={state}"));
    });
    assert_eq!(denied.err(), Some(Failed::Denied("access_denied".into())));
    let silent = browser(&issuer, &known(None), Duration::from_millis(200), |_| {});
    assert_eq!(silent.err(), Some(Failed::Timeout));
    assert!(issuer.bodies(TOKEN).is_empty(), "a code was exchanged");
    issuer.say(|says| says.nonce = Some("replayed".into()));
    let replayed = signed_in(&issuer, &known(None));
    assert!(
        matches!(replayed.err(), Some(Failed::Other(why)) if why.contains("not from this sign-in"))
    );
    Ok(())
}

#[test]
fn plan_use_that_was_not_allowed_keeps_the_registration_and_asks_again() -> TestResult {
    let issuer = fake::start()?;
    issuer.say(|says| says.scope = "openid email".into());
    let Some(Failed::NoPlan(kept)) = signed_in(&issuer, &known(None)).err() else {
        return Err("signed in without the plan".into());
    };
    assert!(!kept.plan && kept.id == ISSUED);
    issuer.say(|says| says.scope = PLAN.into());
    let done = signed_in(&issuer, &known(Some(kept))).map_err(|why| why.to_string())?;
    assert!(client(&done)?.plan);
    let asked = &issuer.bodies("/api/accounts/authorize")[1];
    assert_eq!(param(asked, "prompt"), "consent");
    Ok(())
}

#[test]
fn an_answer_for_another_registration_or_account_changes_nothing() -> TestResult {
    let issuer = fake::start()?;
    let first = signed_in(&issuer, &known(None)).map_err(|why| why.to_string())?;
    let held = known(Some(client(&first)?));
    issuer.say(|says| says.client = Some("oaiapp_OTHER".into()));
    let other = signed_in(&issuer, &held).err();
    assert!(
        matches!(&other, Some(Failed::Other(why)) if why.contains("another registration")),
        "{other:?}"
    );
    // A returning sign-in may leave the client ID out.
    issuer.say(|says| says.client = None);
    signed_in(&issuer, &held).map_err(|why| why.to_string())?;
    let unregistered = signed_in(&issuer, &known(None)).err();
    assert!(
        matches!(&unregistered, Some(Failed::Other(why)) if why.contains("not registered")),
        "{unregistered:?}"
    );
    issuer.say(|says| says.subject = "user-2".into());
    let stranger = signed_in(&issuer, &held).err();
    assert!(
        matches!(&stranger, Some(Failed::Other(why)) if why.contains("--forget")),
        "{stranger:?}"
    );
    Ok(())
}

#[test]
fn cancelling_ends_the_wait_and_a_pasted_address_stands_in_for_the_browser() -> TestResult {
    let issuer = fake::start()?;
    let (to, from) = std::sync::mpsc::channel();
    let run = |cancelled: bool, paste: &mut dyn FnMut() -> Option<String>| {
        let cancel = AtomicBool::new(cancelled);
        let to = to.clone();
        let mut say = move |Progress::Url { url, .. }: Progress| {
            // The browser on another machine ends on an address nothing
            // answers; the operator copies it.
            let _ = to.send(location(&get(&url)));
        };
        let mut hooks = Hooks {
            say: &mut say,
            cancel: &cancel,
            open: &|_| false,
            timeout: Duration::from_secs(5),
            port: 0,
            paste,
            now: NOW,
        };
        flow::browser(&config(&issuer.base), &known(None), &mut hooks)
    };
    assert_eq!(run(true, &mut || None).err(), Some(Failed::Cancelled));
    let _ = from.try_recv();
    let done = run(false, &mut || from.try_recv().ok()).map_err(|why| why.to_string())?;
    assert_eq!(done.key().reveal(), ACCESS);
    let bare = run(false, &mut || Some("just-a-code".into())).err();
    assert!(
        matches!(&bare, Some(Failed::Other(why)) if why.contains("whole address")),
        "{bare:?}"
    );
    Ok(())
}

#[test]
fn an_installation_id_is_a_random_uuid_and_not_the_same_twice() -> TestResult {
    let (one, two) = (
        crate::auth::oauth::host_id()?,
        crate::auth::oauth::host_id()?,
    );
    assert_ne!(one, two);
    let uuid = one.strip_prefix("urn:uuid:").ok_or("not a URN")?;
    let shape: Vec<usize> = uuid.split('-').map(str::len).collect();
    assert_eq!(shape, [8, 4, 4, 4, 12]);
    assert_eq!(uuid.chars().nth(14), Some('4'));
    assert!(uuid.chars().nth(19).is_some_and(|c| "89ab".contains(c)));
    Ok(())
}
