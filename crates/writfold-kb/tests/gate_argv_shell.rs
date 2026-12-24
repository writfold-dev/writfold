//! A gate `argv` that is not a program invocation (#228): `&&` or `||`
//! given to the program as an argument recorded `pass` for a check that
//! never ran (`["true", "&&", "false"]`); a shell word as `argv[0]` named
//! no check. Both are `error[value.shell]` at the definition, so every
//! entry point refuses (proved: `command::direct`, `direct_program_iff`).
//! Removing the call in `gate/def_class.rs` fails this test.
mod support;

use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn define(w: &World, argv: &str) -> TestResult {
    let gates = w.kb.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"check\"\nversion = 1\nclass = \"mechanical\"\nargv = {argv}\ntimeout_seconds = 30\nscope = [\"src/**\"]\n"
    );
    std::fs::write(gates.join("check.toml"), text)?;
    Ok(())
}

fn run(w: &World) -> String {
    let verb = Verb::Gate(GateVerb::Run {
        about: Vec::new(),
        id: "check".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
    });
    let mut request = w.request(verb);
    request.now = Some(NOW);
    match w.run(&request) {
        Ok((text, exit)) => format!("exit={exit}\n{text}"),
        Err(e) => format!("refused: {e:?}"),
    }
}

fn receipts(w: &World) -> usize {
    std::fs::read_dir(w.kb.join(format!("runs/{RUN}/gates")))
        .map(|d| d.flatten().count())
        .unwrap_or(0)
}

#[test]
fn shell_syntax_in_argv_is_refused_and_records_nothing() -> TestResult {
    for argv in [
        r#"["true", "&&", "false"]"#,
        r#"["true", "&&", "cargo", "test"]"#,
        r#"["a", "||", "b"]"#,
        r#"["!", "grep", "-rq", "TODO", "src"]"#,
        r#"["if", "true"]"#,
    ] {
        let w = world(&[])?;
        define(&w, argv)?;
        let before = receipts(&w);
        let out = run(&w);
        assert!(
            out.starts_with("refused:") && out.contains("value.shell"),
            "{argv}: {out}"
        );
        assert_eq!(receipts(&w), before, "{argv}: a receipt was written");
        let mut lint = w.request(Verb::Lint {
            paths: Vec::new(),
            repo: None,
            deny_warnings: false,
            records: false,
        });
        lint.json = true;
        let out = writfold_kb::run(&lint)?;
        assert!(
            out.exit != 0 && out.text.contains("value.shell"),
            "{argv}: {}",
            out.text
        );
    }
    Ok(())
}

#[test]
fn text_a_program_can_be_given_is_accepted() -> TestResult {
    for argv in [
        r#"["cut", "-d", "|", "-f1", "/dev/null"]"#,
        r#"["echo", ";"]"#,
        r#"["time", "true"]"#,
        r#"["sh", "-c", "true && true"]"#,
    ] {
        let w = world(&[])?;
        define(&w, argv)?;
        // Accepted as a definition: run, not refused (whether the program
        // is on this machine's PATH decides pass or unknown, not this).
        let out = run(&w);
        assert!(
            !out.starts_with("refused:") && !out.contains("value.shell"),
            "{argv}: {out}"
        );
    }
    Ok(())
}
