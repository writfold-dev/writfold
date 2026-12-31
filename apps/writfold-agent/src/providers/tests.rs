use super::key::{Held, origin};
use super::*;
use crate::provider::{Endpoint, Secret};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, mpsc};

type TestResult = Result<(), String>;

const KEY: &str = "sk-test-SECRETKEY1234567890";

/// A made-up second provider: its origin is a loopback server's.
fn made_up(base: &'static str) -> Provider {
    Provider {
        id: "acme",
        name: "Acme",
        wire: Wire::Chat,
        keeps: false,
        env: "ACME_API_KEY",
        base,
        base_var: "ACME_BASE_URL",
        oauth: None,
        usage_page: "https://acme.invalid/usage",
        sign_ins: &[],
        scope_codes: &[],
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

/// The plan's list names a model's own effort, and a response's word
/// stands over it (#1573).
#[test]
fn a_responses_own_effort_stands_over_the_lists() {
    let catalog = serde_json::json!({"models": [
        {"slug": "a", "default_reasoning_level": "low"},
        {"slug": "b"},
    ]});
    let reported = super::reported::Reported::default();
    let listed = || {
        for (id, word) in crate::provider::levels(&catalog) {
            reported.listed(&id, &word);
        }
    };
    let own = |id: &str| reported.of(id).map(|own| (own.word, own.listed));
    listed();
    assert_eq!(own("openai/a"), Some(("low".to_owned(), true)));
    assert_eq!(own("b"), None);
    reported.responded("a", "medium");
    listed();
    assert_eq!(own("a"), Some(("medium".to_owned(), false)));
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
    let posted = elsewhere.post("{}", &Arc::default());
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
    let posted = endpoint.post("{}", &Arc::default());
    let why = posted.map(|got| got.cut).map_err(|lost| lost.why);
    assert!(
        why.as_ref().is_err_and(|why| why.contains("307")),
        "{why:?}"
    );
    assert!(saw.try_recv().is_err(), "the redirect was followed");
    Ok(())
}

/// No two rows share an origin (across `base` and every `sign_ins` `places`),
/// no id holds a `/` or repeats, and every row's address has an origin.
#[test]
fn the_table_is_sound() {
    let row_origins = |row: &Provider| -> Vec<url::Origin> {
        let mut all: Vec<url::Origin> = origin(row.base).into_iter().collect();
        for way in row.sign_ins {
            for (place, _) in way.places {
                if let Some(o) = origin(place)
                    && !all.contains(&o)
                {
                    all.push(o);
                }
            }
        }
        all
    };
    for (place, row) in PROVIDERS.iter().enumerate() {
        assert!(
            !row.id.contains('/') && origin(row.base).is_some(),
            "{}",
            row.id
        );
        let ours = row_origins(row);
        for other in PROVIDERS.iter().skip(place + 1) {
            assert_ne!(row.id, other.id);
            let theirs = row_origins(other);
            assert!(
                ours.iter().all(|o| !theirs.contains(o)),
                "{} and {} share an origin",
                row.id,
                other.id
            );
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
        let mut model = crate::provider::OpenAi::new(endpoint, "other".into());
        let choice = ModelChoice {
            id: typed.into(),
            effort: None,
        };
        model.choose(AgentId::MAIN, &choice);
        model.choose(AgentId(1), &choice);
        for agent in [AgentId::MAIN, AgentId(1)] {
            let body = model.body(agent);
            assert!(body.contains(&format!("\"model\":\"{id}\"")), "{body}");
        }
    }
    let session = ModelChoice {
        id: "gpt-6.3-astra".into(),
        effort: None,
    };
    let (told, _) = crate::child_models::told(None, &[], session);
    assert_eq!(told.session.id, "openai/gpt-6.3-astra");
    assert_eq!(told.providers, ["openai", "kimi", "zai"]);
    assert!(told.takes.iter().all(|one| {
        one.id.starts_with("openai/") || one.id.starts_with("kimi/") || one.id.starts_with("zai/")
    }));
    assert!(told.takes.iter().any(|one| one.id.starts_with("kimi/")));
    assert!(told.takes.iter().any(|one| one.id.starts_with("zai/")));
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

/// Kimi Code (#1122): outside-China key reaches api.kimi.ai ONLY and NEVER
/// api.kimi.com; China key reaches api.kimi.com ONLY and NEVER api.kimi.ai.
#[test]
fn kimi_key_is_pinned_strictly_to_chosen_host() -> TestResult {
    let outside = Held::of(
        &KIMI,
        Secret::new(KEY.into())?,
        false,
        Some(KIMI_BASE_OUTSIDE),
    );
    assert!(outside.reaches("https://api.kimi.ai/coding/v1/chat/completions"));
    assert!(outside.reaches("https://api.kimi.ai/coding/v1/usages"));
    assert!(!outside.reaches("https://api.kimi.com/coding/v1/chat/completions"));
    assert!(!outside.reaches("https://api.openai.com/v1/responses"));

    let china = Held::of(
        &KIMI,
        Secret::new(KEY.into())?,
        false,
        Some(KIMI_BASE_CHINA),
    );
    assert!(china.reaches("https://api.kimi.com/coding/v1/chat/completions"));
    assert!(china.reaches("https://api.kimi.com/coding/v1/usages"));
    assert!(!china.reaches("https://api.kimi.ai/coding/v1/chat/completions"));
    assert!(!china.reaches("https://api.z.ai/api/paas/v4/chat/completions"));
    Ok(())
}

/// Kimi Code (#1122) and Z.ai GLM (#1123) model table rows and unknown fallback.
#[test]
fn kimi_and_zai_model_rows_are_present_and_unknown_models_stay_unstated() {
    for id in [
        "k3.2-flash",
        "k3.1-pro",
        "k3.1-pro-highspeed",
        "k3",
        "k3-256k",
        "kimi-for-coding",
        "kimi-for-coding-highspeed",
    ] {
        let bare = models::known(id);
        let full = models::known(&format!("kimi/{id}"));
        assert!(bare.window.is_some(), "{id}");
        assert_eq!(bare.window, full.window, "{id}");
        assert_eq!(bare.efforts, full.efforts, "{id}");
    }
    for id in ["glm-5.4", "glm-5.3", "glm-5.3-flash"] {
        let bare = models::known(id);
        let full = models::known(&format!("zai/{id}"));
        assert_eq!(bare.window, Some(128_000), "{id}");
        assert_eq!(bare.window, full.window, "{id}");
    }
    let unknown = models::known("kimi/unlisted-future-model");
    assert_eq!(unknown.window, None);
    assert_eq!(
        unknown.efforts,
        writfold_harness_view::models::Efforts::Unknown
    );
    assert_eq!(
        unknown.images,
        writfold_core::native::picture::Takes::Unstated
    );
}

/// Z.ai (GLM) (#1123): pay-as-you-go is first with no notice; GLM Coding Plan
/// is second with the mandatory policy notice; endpoints are not interchangeable.
#[test]
fn zai_sign_ins_order_notice_and_endpoint_isolation() {
    assert_eq!(ZAI.sign_ins.len(), 2);
    assert!(!ZAI.sign_ins[0].plan_key);
    assert!(ZAI.sign_ins[0].notice.is_none());
    assert_eq!(ZAI.sign_ins[0].places[0].0, ZAI_BASE_PAYG);

    assert!(ZAI.sign_ins[1].plan_key);
    let notice = ZAI.sign_ins[1].notice;
    assert!(notice.is_some());
    assert_eq!(notice.map(|n| n.page), Some(ZAI_USAGE_POLICY));
    assert_eq!(notice.and_then(|n| n.instead), Some(0));
    assert_eq!(ZAI.sign_ins[1].places[0].0, ZAI_BASE_PLAN);

    assert!(check_zai_base(ZAI_BASE_PAYG, false).is_ok());
    assert!(check_zai_base(ZAI_BASE_PLAN, true).is_ok());
    assert!(check_zai_base(ZAI_BASE_PAYG, true).is_err());
    assert!(check_zai_base(ZAI_BASE_PLAN, false).is_err());
}
