//! What a gate run is about (#1215,
//! `docs/rfcs/2026-12-24-gate-about.md`): the values handed to the command,
//! the refusals, the receipt and `gate verify`.
mod gate_about_support;
mod support;

use gate_about_support::{
    brief, call, define, flags, has, local, newest, receipts, review, rows, run, run_gate, said,
    status,
};
use support::{TestResult, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

#[test]
fn the_command_is_handed_each_value_unchanged_and_the_file_it_digested() -> TestResult {
    let w = world(&[])?;
    define(
        &w,
        "echo",
        "about = [\"value\", \"other\"]\nabout_files = [\"brief\"]\n",
        &[
            "sh",
            "-c",
            r#"printf '%s\0' "$@" > "$WRITFOLD_GATE_ARTIFACTS/argv"; cat "$3" > "$WRITFOLD_GATE_ARTIFACTS/brief""#,
            "sh",
            "{about.value}",
            "--in={about.other}",
            "{about.brief}",
        ],
    )?;
    let value = "a {gate} #1; $(touch x) `id` \"q\" 'q' \u{e9}\u{65e5} {about.other}";
    let other = "x=y -z *";
    std::fs::write(w.code.join("notes.md"), "do the thing\n")?;
    let given = [
        format!("value={value}"),
        format!("other={other}"),
        "brief=demo-service/notes.md".into(),
    ];
    let given: Vec<&str> = given.iter().map(String::as_str).collect();
    let (text, exit) = run_gate(&w, "echo", &given, 60)?;
    assert_eq!(exit, 0, "{text}");
    let receipt = newest(&w)?;
    assert_eq!(receipt["about"]["value"]["text"], value);
    assert_eq!(receipt["about"]["other"]["text"], other);
    // Inside the repository the receipt names the path there.
    assert_eq!(receipt["about"]["brief"]["file"], "notes.md");
    assert_eq!(receipt["about"]["brief"]["bytes"], 13);
    let dir = std::fs::read_dir(local(&w))?
        .flatten()
        .next()
        .ok_or("no local directory")?
        .path();
    let argv = std::fs::read_to_string(dir.join("artifacts/argv"))?;
    let argv: Vec<&str> = argv.split_terminator('\0').collect();
    assert_eq!(argv[0], value, "{argv:?}");
    assert_eq!(argv[1], format!("--in={other}"));
    assert_eq!(argv[2], dir.join("about/brief").display().to_string());
    assert_eq!(
        std::fs::read_to_string(dir.join("artifacts/brief"))?,
        "do the thing\n"
    );
    assert!(!w.code.join("x").exists() && !w.base.join("x").exists());
    Ok(())
}

#[test]
fn every_value_that_is_not_taken_refuses_the_run_and_writes_nothing() -> TestResult {
    let w = world(&[])?;
    review(&w, "")?;
    define(&w, "plain", "", &["true"])?;
    let file = brief(&w, "brief.md", "ok\n")?;
    let big = brief(&w, "big.md", &"x".repeat((1 << 20) + 1))?;
    let long = format!("pr={}", "a".repeat(100_000));
    let ok = format!("brief={file}");
    let secret = format!("pr=ghp_{}", "A1b2C3d4".repeat(4));
    let big = format!("brief={big}");
    let cases: [(&[&str], &str); 16] = [
        (
            &[],
            "not run: gate review is about a pr and a brief; name them: writfold kb gate run review --about pr=VALUE --about brief=FILE",
        ),
        (&["pr=1"], "not run: gate review is about a pr and a brief"),
        (
            &["pr=1", &ok, "issue=2"],
            "gate review declares no about named issue",
        ),
        (&["pr=1", "pr=2", &ok], "--about pr is given twice"),
        (&["pr", &ok], "--about takes NAME=VALUE"),
        (
            &["pr=", &ok],
            "--about pr: the value is not one line of at most 256 bytes",
        ),
        (
            &[&long, &ok],
            "--about pr: the value is not one line of at most 256 bytes",
        ),
        (&["pr=a\nb", &ok], "--about pr: the value is not one line"),
        (&["pr=a\tb", &ok], "--about pr: the value is not one line"),
        (
            &["pr= a", &ok],
            "--about pr: the value has white space at an end",
        ),
        (&["pr=-rf", &ok], "--about pr: the value starts with -"),
        (&[&secret, &ok], "--about pr: the value reads as a secret"),
        (
            &["pr=1", "brief=nothing.md"],
            "--about brief: \"nothing.md\" is not a regular file of at most 1 MiB",
        ),
        (&["pr=1", "brief=."], "it is not a regular file"),
        (&["pr=1", &big], "it is larger"),
        (&["pr=1", "brief="], "no path is given"),
    ];
    for (about, why) in cases {
        let text = said(run_gate(&w, "review", about, 60));
        has(&text, why)?;
        assert!(!text.contains("ghp_A1b2"), "a secret was printed: {text}");
    }
    has(
        &said(run_gate(&w, "plain", &["pr=1"], 60)),
        "gate plain declares no about named pr",
    )?;
    assert!(receipts(&w)?.is_empty());
    assert!(!local(&w).exists(), "a local directory was made");
    Ok(())
}

#[test]
fn a_definition_names_each_value_once_and_uses_it() -> TestResult {
    let w = world(&[])?;
    let cases: [(&str, &[&str], &str); 6] = [
        (
            "about = [\"pr\"]\n",
            &["true"],
            "`argv` holds no {about.pr}",
        ),
        (
            "",
            &["true", "{about.pr}"],
            "names nothing `about` or `about_files` declares",
        ),
        (
            "about = [\"api_token\"]\n",
            &["true", "{about.api_token}"],
            "reads as the name of a secret",
        ),
        ("about = [\"Pr\"]\n", &["true"], "is not a name"),
        (
            "about = [\"a\"]\nabout_files = [\"a\"]\n",
            &["true", "{about.a}"],
            "declares \"a\" a second time",
        ),
        (
            "about = [\"a\", \"b\", \"c\"]\nabout_files = [\"d\", \"e\"]\n",
            &["true", "{about.a}{about.b}{about.c}{about.d}{about.e}"],
            "at most 4 things",
        ),
    ];
    for (extra, argv, why) in cases {
        define(&w, "bad", extra, argv)?;
        has(&said(run_gate(&w, "bad", &[], 60)), why)?;
    }
    Ok(())
}

#[test]
fn a_copy_the_command_changes_makes_the_outcome_unknown() -> TestResult {
    let w = world(&[])?;
    define(
        &w,
        "review",
        "about_files = [\"brief\"]\n",
        &[
            "sh",
            "-c",
            "chmod u+w \"$1\"; echo more >> \"$1\"",
            "sh",
            "{about.brief}",
        ],
    )?;
    let file = brief(&w, "brief.md", "ok\n")?;
    let (text, exit) = run_gate(&w, "review", &[&format!("brief={file}")], 60)?;
    assert_eq!(exit, 2, "{text}");
    has(&text, "the copy of brief changed while the command ran")?;
    assert_eq!(newest(&w)?["result"]["subject_moved"], true);
    // The file it was given is as it was.
    assert_eq!(std::fs::read_to_string(w.base.join("brief.md"))?, "ok\n");
    // A gate of files alone has one row.
    let (text, _) = status(&w, &[], 90)?;
    assert_eq!(rows(&text).len(), 1, "{text}");
    Ok(())
}

#[test]
fn verify_takes_the_copy_or_the_same_bytes_given_and_otherwise_cannot_agree() -> TestResult {
    let w = world(&[])?;
    review(&w, "")?;
    let file = brief(&w, "brief.md", "ok\n")?;
    run(&w, "5", &file, 60)?;
    let receipt = receipts(&w)?.remove(0);
    let receipt = receipt.strip_prefix(&w.kb)?.display().to_string();
    let verify = |about: &[&str], at: i64| {
        let verb = GateVerb::Verify {
            receipt: receipt.clone(),
            repo: Some(w.code.clone()),
            about: flags(about),
        };
        call(&w, Verb::Gate(verb), at)
    };
    has(&verify(&[], 90)?.0, "[agree]")?;
    std::fs::remove_dir_all(local(&w))?;
    let (text, _) = verify(&[], 120)?;
    has(&text, "[inconclusive]")?;
    has(&text, "the bytes this receipt was about are not here")?;
    has(&verify(&["brief=brief.md"], 150)?.0, "[agree]")?;
    brief(&w, "brief.md", "other\n")?;
    has(&verify(&["brief=brief.md"], 180)?.0, "[inconclusive]")?;
    has(&said(verify(&["pr=5"], 200)), "takes only a file")?;
    Ok(())
}

/// A gate without the keys is what it was before them: its definition
/// digest is over the same lines and its receipt has the same keys (the
/// golden files hold its rows byte for byte).
#[test]
fn a_gate_without_the_keys_has_the_digest_and_the_receipt_it_had() -> TestResult {
    use sha2::{Digest, Sha256};
    let w = world(&[])?;
    define(&w, "plain", "", &["true"])?;
    let (text, exit) = run_gate(&w, "plain", &[], 60)?;
    assert_eq!(exit, 0, "{text}");
    let receipt = newest(&w)?;
    let lines = "writfold-gate/1\nid=plain\nversion=1\nclass=observed\nargv=[\"true\"]\nworkdir=.\ntimeout_seconds=60\nscope=[\"src/ledger.rs\"]\n";
    let digest: String = Sha256::digest(lines.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(receipt["definition"]["digest"], format!("sha256:{digest}"));
    let keys: Vec<&String> = receipt.as_object().ok_or("no object")?.keys().collect();
    let was = [
        "class",
        "command",
        "definition",
        "digest",
        "evaluator",
        "gate",
        "output",
        "recorded",
        "result",
        "run",
        "schema",
        "seq",
        "subject",
        "version",
    ];
    assert_eq!(keys, was);
    Ok(())
}
