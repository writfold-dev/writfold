use super::key::{Held, origin};
use super::unoffered::KIMI_ROW;
use super::*;
use crate::provider::{Endpoint, Secret};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

type TestResult = Result<(), String>;

const KEY: &str = "sk-test-SECRETKEY1234567890";

/// A made-up second provider: its origin is a loopback server's.
fn made_up(base: &'static str) -> Provider {
    Provider {
        id: "acme",
        name: "Acme",
        env: "ACME_API_KEY",
        base,
        base_var: "ACME_BASE_URL",
        oauth: None,
        sign_ins: &[],
        scope_codes: &[],
        wire: super::wire::Wire::Responses,
    }
}

/// A server that answers every request with `status` and hands on what it
/// was asked.
fn server(status: &'static str) -> Result<(String, mpsc::Receiver<String>), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let Some(asked) = read(&mut stream) else {
                return;
            };
            if tx.send(asked).is_err() {
                return;
            }
            let answer =
                format!("HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
            if stream.write_all(answer.as_bytes()).is_err() {
                return;
            }
        }
    });
    Ok((format!("http://{address}/v1"), rx))
}

/// A whole request: its head, and as much body as it said.
fn read(stream: &mut std::net::TcpStream) -> Option<String> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = stream.read(&mut chunk).ok()?;
        bytes.extend_from_slice(chunk.get(..n)?);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            if n == 0 {
                return None;
            }
            continue;
        };
        let length = head
            .lines()
            .filter_map(|line| {
                let line = line.to_ascii_lowercase();
                line.strip_prefix("content-length:")?
                    .trim()
                    .parse::<usize>()
                    .ok()
            })
            .next()
            .unwrap_or(0);
        if n == 0 || body.len() >= length {
            return Some(text);
        }
    }
}

fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

#[test]
fn a_key_reaches_its_own_origin_and_no_other() -> TestResult {
    let (acme, acme_saw) = server("200 OK")?;
    let (other, other_saw) = server("200 OK")?;
    let acme = leaked(acme);
    let held = Held::of(&made_up(acme), Secret::new(KEY.into())?, false, None);
    Endpoint::with(acme.to_owned(), held.clone()).catalog()?;
    let asked = acme_saw.recv().map_err(|e| e.to_string())?;
    assert!(asked.contains(KEY), "{asked}");

    let elsewhere = Endpoint::with(other, held);
    let refused = elsewhere.catalog();
    assert!(refused.is_err_and(|why| why.contains("nothing was sent")));
    let posted = elsewhere.post("{}", &AtomicBool::new(false));
    assert!(posted.is_err_and(|lost| lost.why.contains("nothing was sent")));
    assert!(other_saw.try_recv().is_err(), "a request was sent");

    let theirs = Held::of(&OPENAI, Secret::new(KEY.into())?, false, None);
    assert!(Endpoint::with(acme.to_owned(), theirs).catalog().is_err());
    assert!(acme_saw.try_recv().is_err());
    Ok(())
}

#[test]
fn a_scheme_or_a_port_makes_another_origin() -> TestResult {
    let held = Held::at(Secret::new(KEY.into())?, &["http://localhost:8080/v1"]);
    assert!(held.reaches("http://LOCALHOST:8080/other"));
    for address in [
        "http://localhost:9090/v1",
        "https://localhost:8080/v1",
        "http://localhost.example.com:8080/v1",
        "http://localhost:8080@example.com/v1",
        "not an address",
    ] {
        assert!(!held.reaches(address), "{address}");
    }
    let https = Held::at(Secret::new(KEY.into())?, &["https://api.openai.com"]);
    assert!(https.reaches("https://api.openai.com:443/v1"));
    assert!(!https.reaches("http://api.openai.com/v1"));
    Ok(())
}

/// The operator's gateway joins an API key's origins; a plan's token follows
/// it only to this machine.
#[test]
fn the_address_the_operator_names() -> TestResult {
    let secret = || Secret::new(KEY.into());
    let gateway = Some("https://gateway.example.com/v1");
    let key = Held::of(&OPENAI, secret()?, false, gateway);
    assert!(key.reaches("https://gateway.example.com/v1/responses"));
    assert!(key.reaches("https://api.openai.com/v1/responses"));
    let plan = Held::of(&OPENAI, secret()?, true, gateway);
    assert!(!plan.reaches("https://gateway.example.com/v1/responses"));
    assert!(plan.reaches("https://api.openai.com/v1/responses"));
    let local = Held::of(&OPENAI, secret()?, true, Some("http://127.0.0.1:4000/v1"));
    assert!(local.reaches("http://127.0.0.1:4000/v1/models"));
    Ok(())
}

#[test]
fn a_redirect_is_not_followed() -> TestResult {
    let (there, saw) = server("200 OK")?;
    let to = leaked(format!(
        "307 Temporary Redirect\r\nLocation: {there}/responses"
    ));
    let (here, _asked) = server(to)?;
    let endpoint = Endpoint::new(here, Secret::new(KEY.into())?);
    let posted = endpoint.post("{}", &AtomicBool::new(false));
    let why = posted.map(|got| got.cut).map_err(|lost| lost.why);
    assert!(
        why.as_ref().is_err_and(|why| why.contains("307")),
        "{why:?}"
    );
    assert!(saw.try_recv().is_err(), "the redirect was followed");
    Ok(())
}

/// No two rows share an origin, no id holds a `/` or repeats, and every
/// row's address has an origin.
#[test]
fn the_table_is_sound() {
    // With the rows not yet offered: offering one must not be what finds it.
    let rows = [OPENAI, KIMI_ROW];
    for (place, row) in rows.iter().enumerate() {
        assert!(
            !row.id.contains('/') && origin(row.base).is_some(),
            "{}",
            row.id
        );
        for other in rows.iter().skip(place + 1) {
            assert!(row.id != other.id && origin(row.base) != origin(other.base));
        }
    }
}

/// Every source file of a folder but the tests, with its text.
fn sources(folder: &std::path::Path) -> Result<Vec<(String, String)>, String> {
    let mut found = Vec::new();
    let said = |why: std::io::Error| why.to_string();
    for entry in std::fs::read_dir(folder).map_err(said)? {
        let path = entry.map_err(said)?.path();
        let name = path.to_string_lossy().into_owned();
        if path.is_dir() {
            if !name.ends_with("tests") {
                found.extend(sources(&path)?);
            }
        } else if !name.ends_with("tests.rs") {
            let text = std::fs::read_to_string(&path).map_err(said)?;
            found.push((name, text));
        }
    }
    Ok(found)
}

/// A credential goes on a request in `key` and nowhere else.
#[test]
fn one_place_sets_the_header() -> TestResult {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let found: Vec<String> = sources(&source)?
        .into_iter()
        .filter(|(_, text)| text.contains("\"Authorization\""))
        .map(|(name, _)| name)
        .collect();
    assert!(
        found.len() == 1 && found.iter().all(|one| one.ends_with("providers/key.rs")),
        "{found:?}"
    );
    Ok(())
}

/// `openai/x` and `x` are one model: a request's bytes are the same, the
/// lists hold the full name, and an id with a `/` of its own is whole.
#[test]
fn a_name_in_full_and_bare_is_one_model() -> TestResult {
    use writfold_harness::{event::ModelChoice, id::AgentId, port::Model};
    for (typed, id) in [
        ("gpt-6.3-astra", "gpt-6.3-astra"),
        ("openai/gpt-6.3-astra", "gpt-6.3-astra"),
        ("meta/llama", "meta/llama"),
        ("openai/meta/llama", "meta/llama"),
    ] {
        assert_eq!((wire(typed), short(typed)), (id.to_owned(), id.to_owned()));
        assert_eq!(full(typed), format!("openai/{id}"));
        let key = Secret::new(KEY.into())?;
        let endpoint = Endpoint::new("http://127.0.0.1:1/v1".into(), key);
        let mut model = crate::provider::Adapter::new(endpoint, "other".into());
        let choice = ModelChoice {
            id: typed.into(),
            effort: None,
        };
        model.choose(AgentId::MAIN, &choice);
        model.choose(AgentId(1), &choice);
        for agent in [AgentId::MAIN, AgentId(1)] {
            let body = model.body(agent).unwrap_or_default();
            assert!(body.contains(&format!("\"model\":\"{id}\"")), "{body}");
        }
    }
    let session = ModelChoice {
        id: "gpt-6.3-astra".into(),
        effort: None,
    };
    let (told, _) = crate::child_models::told(None, &[], session);
    assert_eq!(told.session.id, "openai/gpt-6.3-astra");
    assert_eq!(told.providers, ["openai"]);
    assert!(told.takes.iter().all(|one| one.id.starts_with("openai/")));
    Ok(())
}

/// No screen knows a provider by name: the view crate holds no row's id or
/// name outside its tests; it is told them.
#[test]
fn no_view_file_names_a_provider() -> TestResult {
    let view = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/writfold-harness-view/src");
    let mut found = Vec::new();
    for (name, text) in sources(&view)? {
        for row in PROVIDERS {
            if text.contains(row.id) || text.contains(row.name) {
                found.push(format!("{name}: {}", row.name));
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
    Ok(())
}

/// No request carries a key in the clear off this machine, even to an origin
/// that is the key's own: `authorize` holds it, not only `check`.
#[test]
fn no_key_in_the_clear_off_this_machine() -> TestResult {
    let agent = ureq::AgentBuilder::new().build();
    for address in [
        "http://example.com/v1",
        "http://localhost.example.com/v1",
        "http://localhost:1@example.com/v1",
        "ftp://localhost/v1",
    ] {
        let held = Held::at(Secret::new(KEY.into())?, &[address]);
        let said = held.authorize(agent.get(address)).map(|_| ());
        assert!(said.is_err(), "{address}");
        let endpoint = Endpoint::new(address.to_owned(), Secret::new(KEY.into())?);
        assert!(endpoint.check().is_err(), "{address}");
    }
    for address in [
        "http://127.0.0.1:1/v1",
        "http://[::1]:1/v1",
        "http://LocalHost/v1",
        "https://example.com/v1",
    ] {
        let held = Held::at(Secret::new(KEY.into())?, &[address]);
        assert!(held.authorize(agent.get(address)).is_ok(), "{address}");
        assert!(
            Endpoint::new(address.to_owned(), Secret::new(KEY.into())?)
                .check()
                .is_ok()
        );
    }
    Ok(())
}

/// An address whose user part reads like the provider's host is another
/// host, and gets no plan token.
#[test]
fn a_user_part_is_not_the_host() -> TestResult {
    let address = "https://api.openai.com@elsewhere.example/v1";
    let held = Held::of(&OPENAI, Secret::new(KEY.into())?, true, Some(address));
    assert!(!held.reaches(address));
    let request = ureq::AgentBuilder::new().build().get(address);
    assert!(held.authorize(request).is_err());
    Ok(())
}

/// Kimi's row before it is offered: its key is for the coding address of the
/// international site, over TLS, and nowhere else; and nothing lists it.
#[test]
fn kimis_key_goes_to_its_coding_address_and_the_row_is_not_offered() -> TestResult {
    let held = Held::of(&KIMI_ROW, Secret::new(KEY.into())?, false, None);
    assert!(held.reaches("https://api.kimi.ai/coding/v1/chat/completions"));
    for elsewhere in [
        "http://api.kimi.ai/coding/v1",
        "https://api.kimi.com/coding/v1",
        "https://api.openai.com/v1",
    ] {
        assert!(!held.reaches(elsewhere), "{elsewhere}");
    }
    assert_eq!(KIMI_ROW.env, "KIMI_API_KEY");
    assert!(PROVIDERS.iter().all(|row| row.id != KIMI_ROW.id));
    assert!(!models::ids().iter().any(|id| id.starts_with('k')));
    assert_eq!(models::known("k3").window, None);
    Ok(())
}

/// What `/model` and `spawn` will read once the row is offered.
#[test]
fn kimis_models_have_their_windows_and_efforts() {
    let rows = [OPENAI, KIMI_ROW];
    let k3 = models::of(&rows, "k3");
    assert_eq!(k3.window, Some(262_144));
    assert_eq!(k3.efforts, ["low", "high", "max"]);
    let highspeed = models::of(&rows, "kimi-for-coding-highspeed");
    assert!(highspeed.window.is_some() && highspeed.efforts.is_empty());
    assert_eq!(models::of(&rows, "gpt-6-luna").window, Some(1_050_000));
}
