//! The host's MCP call (#469), against a fake stdio server
//! (`tests/fixtures/fake_mcp.py`).
use super::*;

fn fixture() -> String {
    format!("{}/tests/fixtures/fake_mcp.py", env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> writfold_runtime::testdir::Dir {
    writfold_runtime::testdir::Dir::new(&format!("mcp-{name}"))
        .unwrap_or_else(|_| std::process::abort())
}

fn server(mode: &str, record: &std::path::Path, env: &[&str]) -> Server {
    Server {
        name: "fake".into(),
        command: vec![
            "python3".into(),
            fixture(),
            mode.into(),
            record.display().to_string(),
        ],
        env: env.iter().map(|name| (*name).to_owned()).collect(),
        line: 1,
    }
}

fn quick() -> Limits {
    Limits {
        // A guard against a hang, as long as the real one: a server here
        // answers in a second, but not on a machine that is busy.
        wait: Duration::from_secs(60),
        cap: 4096,
    }
}

fn ask(mode: &str, env: &[&str], limits: Limits) -> (Result<String, String>, Vec<u8>) {
    let dir = scratch(mode);
    let record = dir.join("record");
    let got = call(
        &server(mode, &record, env),
        &dir,
        ("post", "text", "Shipped the fix.\n\nTests pass: \u{e9}\n"),
        limits,
    );
    (got, std::fs::read(&record).unwrap_or_default())
}

#[test]
fn a_good_call_sends_exactly_the_bytes_and_returns_the_tools_text() {
    let (got, recorded) = ask("good", &[], quick());
    assert_eq!(got, Ok("posted".to_owned()));
    assert_eq!(
        recorded,
        "Shipped the fix.\n\nTests pass: \u{e9}\n".as_bytes()
    );
}

#[test]
fn a_server_that_never_answers_times_out_and_is_stopped() {
    let limits = Limits {
        wait: Duration::from_millis(1500),
        cap: 4096,
    };
    let started = Instant::now();
    let (got, _) = ask("slow", &[], limits);
    let why = got.err().unwrap_or_default();
    assert!(why.contains("did not answer in time"), "{why}");
    // The call did not wait for the server, which is silent for 15 minutes.
    // Not a bound on speed: starting a process has taken over 30 seconds in
    // the release gate, whose container runs at its memory limit.
    let took = started.elapsed();
    assert!(took < Duration::from_secs(300), "{took:?}");
}

#[test]
fn output_over_the_cap_is_refused() {
    let (got, _) = ask("big", &[], quick());
    let why = got.err().unwrap_or_default();
    assert!(why.contains("went over the cap"), "{why}");
}

#[test]
fn a_server_that_exits_early_is_an_error_naming_it() {
    let (got, recorded) = ask("exit", &[], quick());
    let why = got.err().unwrap_or_default();
    assert!(
        why.contains("MCP server fake") && why.contains("exited"),
        "{why}"
    );
    assert!(recorded.is_empty(), "no call reached it");
}

#[test]
fn a_tool_that_reports_failure_is_a_failure() {
    let (got, _) = ask("fail", &[], quick());
    assert!(got.err().unwrap_or_default().contains("reported a failure"));
}

#[test]
fn the_server_gets_a_clean_environment_and_only_the_variables_named() {
    let (got, _) = ask("env", &["HOME"], quick());
    let seen = got.unwrap_or_default();
    assert_eq!(seen, "HOME", "only the named variable is passed: {seen}");
    let (none, _) = ask("env", &[], quick());
    assert_eq!(none.unwrap_or_default(), "");
}

#[test]
fn a_route_name_splits_into_server_and_tool() {
    assert_eq!(
        split("mcp__slack__post_message"),
        Some(("slack", "post_message"))
    );
    assert_eq!(split("mcp__slack"), None);
    assert_eq!(split("sh post.sh"), None);
}
