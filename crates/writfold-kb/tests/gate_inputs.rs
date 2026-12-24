//! Gate inputs (#116, `docs/rfcs/2026-12-04-gate-inputs.md`): a command
//! gate may declare the files and directories its checker reads beside its
//! definition (`inputs = ["vale.ini", "styles/"]`). Their membership and
//! bytes are part of the definition digest, so an edit to a rule only, or a
//! rule added or removed only, makes the receipt stale; restoring the bytes
//! makes it satisfied again. An input that does not read leaves the
//! definition refused (never an empty inventory), and inputs that change
//! while the command runs make the outcome unknown.
mod support;

use std::path::{Path, PathBuf};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn gates(w: &World) -> PathBuf {
    w.kb.join(".writfold/gates")
}

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// The `prose` gate, reading `vale.ini` and `styles/` beside itself.
fn define(w: &World, script: &str, inputs: &str) -> TestResult {
    let argv = serde_json::to_string(&["sh", "-c", script])?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"prose\"\nversion = 1\nclass = \"mechanical\"\nargv = {argv}\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\n{inputs}"
    );
    put(&gates(w).join("prose.toml"), &text)?;
    put(&gates(w).join("prose/vale.ini"), "StylesPath = styles\n")?;
    put(
        &gates(w).join("prose/styles/Team/Terms.yml"),
        "level: error\n",
    )?;
    Ok(())
}

const INPUTS: &str = "inputs = [\"prose/vale.ini\", \"prose/styles/\"]\n";

fn gate(w: &World, verb: GateVerb) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(NOW + 60);
    w.run(&request)
}

fn run(w: &World) -> TestResult<(String, u8)> {
    gate(
        w,
        GateVerb::Run {
            about: Vec::new(),
            id: "prose".into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
            record: None,
            base: None,
        },
    )
}

fn status(w: &World) -> TestResult<String> {
    let (text, _) = gate(
        w,
        GateVerb::Status {
            about: Vec::new(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        },
    )?;
    Ok(text)
}

fn state(w: &World) -> TestResult<String> {
    let text = status(w)?;
    let line = (text.lines().find(|l| l.starts_with("gate prose [")))
        .ok_or(format!("no prose row:\n{text}"))?;
    Ok(line["gate prose [".len()..]
        .split(']')
        .next()
        .unwrap_or_default()
        .to_owned())
}

fn receipts(w: &World) -> TestResult<Vec<PathBuf>> {
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .collect();
    out.sort();
    Ok(out)
}

#[test]
fn config_only_and_membership_only_drift_make_the_receipt_stale() -> TestResult {
    let w = world(&[])?;
    define(&w, "true", INPUTS)?;
    let (text, exit) = run(&w)?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(state(&w)?, "satisfied");
    let rule = gates(&w).join("prose/styles/Team/Terms.yml");

    // A rule's bytes only: the prose and the definition text are unchanged.
    put(&rule, "level: warning\n")?;
    assert_eq!(state(&w)?, "stale");
    put(&rule, "level: error\n")?;
    assert_eq!(state(&w)?, "satisfied", "the bound bytes again");

    // Membership only: a rule added, then removed.
    let added = gates(&w).join("prose/styles/Team/New.yml");
    put(&added, "")?;
    assert_eq!(state(&w)?, "stale");
    std::fs::remove_file(&added)?;
    assert_eq!(state(&w)?, "satisfied");

    // A rule renamed keeps every byte and changes the membership.
    let renamed = gates(&w).join("prose/styles/Team/Words.yml");
    std::fs::rename(&rule, &renamed)?;
    assert_eq!(state(&w)?, "stale");
    std::fs::rename(&renamed, &rule)?;

    // An edit outside the declared inputs changes nothing.
    put(&gates(&w).join("notes.txt"), "unrelated\n")?;
    assert_eq!(state(&w)?, "satisfied");
    Ok(())
}

#[test]
fn an_input_that_does_not_read_is_never_met_and_nothing_runs() -> TestResult {
    let w = world(&[])?;
    let marker = w.base.join("ran");
    define(&w, &format!("touch {}", marker.display()), INPUTS)?;
    std::fs::remove_dir_all(gates(&w).join("prose/styles"))?;
    let text = status(&w)?;
    assert!(
        text.contains(".writfold/gates/prose.toml [invalid] input prose/styles/"),
        "{text}"
    );
    assert!(text.contains("prose/styles/"), "{text}");
    let refused = match run(&w) {
        Ok((text, exit)) => format!("exit {exit}: {text}"),
        Err(e) => format!("{e:?}"),
    };
    assert!(refused.contains("bind nothing"), "{refused}");
    assert!(!marker.exists(), "the command ran");
    assert!(receipts(&w)?.is_empty(), "a receipt was written");
    Ok(())
}

#[test]
fn inputs_edited_while_the_command_runs_make_it_unknown() -> TestResult {
    let w = world(&[])?;
    let rule = gates(&w).join("prose/styles/Team/Terms.yml");
    define(&w, &format!("printf 'x' >> {}", rule.display()), INPUTS)?;
    let (text, _) = run(&w)?;
    assert!(
        text.contains("an input changed while the command ran"),
        "{text}"
    );
    let found = receipts(&w)?;
    let [path] = found.as_slice() else {
        return Err(format!("{} receipts", found.len()).into());
    };
    let value: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    assert_eq!(value["result"]["outcome"], "unknown");
    assert_eq!(value["result"]["subject_moved"], true);
    Ok(())
}

#[test]
fn inputs_are_for_command_gates_only() -> TestResult {
    let w = world(&[])?;
    put(
        &gates(&w).join("wording.toml"),
        "schema = \"writfold-gate/1\"\nid = \"wording\"\nversion = 1\nclass = \"attested\"\nscope = [\"README.md\"]\ninputs = [\"x.ini\"]\n",
    )?;
    let text = status(&w)?;
    assert!(
        text.contains(".writfold/gates/wording.toml [invalid]"),
        "{text}"
    );
    assert!(
        text.contains("`inputs` is for mechanical and observed"),
        "{text}"
    );
    Ok(())
}

fn deliver(
    w: &World,
    verb: writfold_kb::deliver::DeliverVerb,
    at: i64,
) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Deliver(verb));
    request.now = Some(at);
    w.run(&request)
}

fn check_state(text: &str) -> String {
    (text.lines())
        .find_map(|l| l.strip_prefix("  check: terms ["))
        .and_then(|rest| rest.split(']').next())
        .unwrap_or("absent")
        .to_owned()
}

/// A candidate gate (a delivery check) binds its inputs the same way: a
/// rule edited after `deliver check` leaves the candidate's check stale in
/// `deliver status`, without the message changing.
#[test]
fn a_candidate_check_goes_stale_on_a_rule_edit() -> TestResult {
    use writfold_kb::deliver::DeliverVerb;
    use writfold_kb::deliver::candidate::Prepare;
    let w = world(&["commit-message"])?;
    put(
        &gates(&w).join("terms.toml"),
        "schema = \"writfold-gate/1\"\nid = \"terms\"\nversion = 1\nclass = \"mechanical\"\nsubject = \"candidate\"\nargv = [\"sh\", \"-c\", \"true\", \"x\", \"{candidate}\"]\ntimeout_seconds = 5\ninputs = [\"terms/\"]\n",
    )?;
    let rule = gates(&w).join("terms/accept.txt");
    put(&rule, "ledger\n")?;
    put(
        &w.kb.join(".writfold/deliveries/m.toml"),
        "schema = \"writfold-delivery-mode/1\"\nmode = \"m\"\ngates = [\"terms\"]\n",
    )?;
    let from = w.base.join("message.txt");
    std::fs::write(&from, "Batch ledger writes\n")?;
    let prepare = Prepare {
        parts: Vec::new(),
        mode: "m".into(),
        from,
        audience: Some("external".into()),
        destination: Some("harbor main".into()),
        run: Some(RUN.into()),
        invocation: None,
    };
    deliver(&w, DeliverVerb::Prepare(prepare), NOW)?;
    let check = DeliverVerb::Check {
        candidate: None,
        check: None,
        run: Some(RUN.into()),
        mode: None,
    };
    let (text, _) = deliver(&w, check, NOW + 60)?;
    let passed = check_state(&text);
    let status = || {
        let verb = DeliverVerb::Status {
            candidate: None,
            run: Some(RUN.into()),
            all: false,
        };
        deliver(&w, verb, NOW + 120).map(|(t, _)| t)
    };
    let before = status()?;
    assert_eq!(check_state(&before), passed, "{text}\n{before}");
    assert!(passed != "stale" && passed != "absent", "{text}");
    put(&rule, "ledger\nflush\n")?;
    let after = status()?;
    assert_eq!(check_state(&after), "stale", "{after}");

    // Inputs that do not read: the check is refused, never passed.
    std::fs::remove_dir_all(gates(&w).join("terms"))?;
    let check = DeliverVerb::Check {
        candidate: None,
        check: None,
        run: Some(RUN.into()),
        mode: None,
    };
    let refused = match deliver(&w, check, NOW + 180) {
        Ok((text, exit)) => format!("exit {exit}: {text}"),
        Err(e) => format!("{e:?}"),
    };
    assert!(refused.contains("bind nothing"), "{refused}");
    assert!(!refused.starts_with("exit 0"), "{refused}");
    Ok(())
}
