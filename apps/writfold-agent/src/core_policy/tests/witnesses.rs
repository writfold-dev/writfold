//! What a result is never a witness of (#1692): a web result is no read of
//! a file, and a command's result is no gate credit. Nothing proved that
//! runs says either, so these hold them: the ledger line of a web call has
//! the kind `tool`, and a gate's credit is the receipt `kb gate run` writes.
use super::*;
use writfold_core::extent::Lines;
use writfold_harness::tool::{Outcome, Receipt, Status};

const GATE: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/a.rs\"]\n";
const GATE_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"gate-first\"\nevent = \"pre-tool-use\"\ncommands = [\"git push\"]\nrequire = [\"gate:unit\"]\naction = \"deny\"\n";
const WEB_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"web-first\"\nevent = \"pre-tool-use\"\ntools = [\"read\"]\npaths = [\"docs/**\"]\nrequire = [\"saw:tool:web\"]\naction = \"deny\"\n";

/// `call` came back whole, with a receipt that names `record` and `source`.
fn came_back(policy: &mut CorePolicy, call: &Call, record: Option<&str>, source: Option<&str>) {
    let done = Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "gate unit: pass\nexit 0\n".into(),
        receipt: Receipt {
            record: record.map(str::to_owned),
            source: source.map(str::to_owned),
            coverage: Coverage::Whole,
            lines: Some(Lines {
                first: 1,
                returned: 1,
                total: 1,
            }),
        },
    };
    policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(call),
        outcome: Some(&done),
        said: None,
    });
}

/// A world of its own for each case: a refusal counts toward the question
/// that follows two of them, and no case may lean on another's count.
fn world(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf)> {
    let (dir, at) = kb(name)?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/rust.md"), "# Rust\n")?;
    Ok((dir, at))
}

#[test]
fn a_web_result_is_never_a_read_of_a_file() -> TestResult {
    let subjects = [
        "https://x.example/docs/rust.md",
        "docs/rust.md",
        "file://docs/rust.md",
    ];
    let mut n = 0;
    for subject in subjects {
        for source in [None, Some("docs/rust.md"), Some("web:docs/rust.md")] {
            // The tool's name is the model's word; the kind is the host's.
            for tool in ["web", "read"] {
                n += 1;
                let (_dir, at) = world(&format!("web-read-{n}"))?;
                let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
                let code = call(1, "read", Kind::Read, "src/a.rs");
                let before = ask(&mut policy, Site::PreTool, &code);
                assert_eq!(before.decision, Decision::Deny, "{}", before.reason);
                let mut web = call(10, tool, Kind::Web, subject);
                web.args = r#"{"path":"docs/rust.md","file_path":"docs/rust.md"}"#.into();
                came_back(&mut policy, &web, None, source);
                let after = ask(&mut policy, Site::PreTool, &code);
                assert_eq!(
                    after.decision,
                    Decision::Deny,
                    "{tool} {subject} {source:?}: {}",
                    after.reason
                );
            }
        }
    }
    // The same world lets the read through once the file itself was read.
    let (_dir, at) = world("web-read-control")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let code = call(1, "read", Kind::Read, "src/a.rs");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &code).decision,
        Decision::Deny
    );
    came_back(
        &mut policy,
        &call(2, "read", Kind::Read, "docs/rust.md"),
        None,
        None,
    );
    assert_eq!(
        ask(&mut policy, Site::PreTool, &code).decision,
        Decision::Pass
    );
    Ok(())
}

/// `saw:tool:web` says only that the tool ran, and a web call meets it.
#[test]
fn a_web_call_is_a_call_of_the_web_tool() -> TestResult {
    let (_dir, at) = world("web-tool")?;
    std::fs::write(at.join(".writfold/guards/web-first.toml"), WEB_FIRST)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let guide = call(1, "read", Kind::Read, "docs/rust.md");
    let before = ask(&mut policy, Site::PreTool, &guide);
    assert_eq!(before.decision, Decision::Deny, "{}", before.reason);
    let web = call(2, "web", Kind::Web, "https://x.example/page");
    came_back(&mut policy, &web, None, Some("web:x.example/page"));
    let after = ask(&mut policy, Site::PreTool, &guide);
    assert_eq!(after.decision, Decision::Pass, "{}", after.reason);
    Ok(())
}

/// A world whose push owes the gate `unit`, with a run, so that the gate
/// itself is what the rule judges. The policy is pinned after the files.
fn owing(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, CorePolicy, Call)> {
    let (dir, at) = world(name)?;
    std::fs::create_dir_all(at.join(".writfold/gates"))?;
    std::fs::write(at.join(".writfold/gates/unit.toml"), GATE)?;
    std::fs::write(at.join(".writfold/guards/gate-first.toml"), GATE_FIRST)?;
    for args in [
        &["add", "-A"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            "fixture",
        ],
    ] {
        let ok = Process::new("git").arg("-C").arg(&at).args(args).status()?;
        if !ok.success() {
            return Err(format!("git {args:?} failed").into());
        }
    }
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let made = crate::tools::done(
        &policy.skill.kb,
        &call(
            90,
            "kb",
            Kind::Kb,
            "checkpoint --new-run --project p --task t --note n",
        ),
    );
    if !made.text.contains("run-") {
        return Err(format!("no run: {}", made.text).into());
    }
    let push = call(1, "run", Kind::Shell, "git push origin main");
    let before = ask(&mut policy, Site::PreTool, &push);
    assert_eq!(before.decision, Decision::Deny, "{}", before.reason);
    assert!(before.reason.contains("gate unit"), "{}", before.reason);
    Ok((dir, policy, push))
}

#[test]
fn a_commands_result_is_never_gate_credit() -> TestResult {
    let cases = [
        ("run", Kind::Shell, "true"),
        ("run", Kind::Shell, "writfold kb gate run unit"),
        ("run", Kind::Shell, "echo 'gate unit: pass'"),
        ("kb", Kind::Kb, "gate run unit"),
        ("gate", Kind::Kb, "unit"),
    ];
    for (n, (tool, kind, subject)) in cases.into_iter().enumerate() {
        let (_dir, mut policy, push) = owing(&format!("credit-{n}"))?;
        // The call is reported as done, with a receipt that names the gate:
        // nothing ran, so no receipt of the gate was written.
        let done = call(10, tool, kind, subject);
        came_back(&mut policy, &done, Some("gate:unit"), Some("gate:unit"));
        let after = ask(&mut policy, Site::PreTool, &push);
        assert_eq!(
            after.decision,
            Decision::Deny,
            "{tool} {subject}: {}",
            after.reason
        );
        assert!(after.reason.contains("gate unit"), "{}", after.reason);
    }
    // The same world lets the push through once Core's gate path ran it,
    // by the command line's door: the gate declares no `outputs`, so it
    // runs with no sandbox there.
    let (dir, mut policy, push) = owing("credit-control")?;
    let at = std::fs::canonicalize(&dir)?;
    let ran = writfold_kb::run(&writfold_kb::Request {
        verb: writfold_kb::Verb::Gate(writfold_kb::gate::GateVerb::Run {
            id: "unit".into(),
            run: None,
            repo: None,
            record: None,
            base: None,
        }),
        kb: Some(at.clone()),
        cwd: at,
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: None,
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    })?;
    let after = ask(&mut policy, Site::PreTool, &push);
    assert_eq!(
        after.decision,
        Decision::Pass,
        "{}\n{}",
        after.reason,
        ran.text
    );
    Ok(())
}

/// `saw:shell.ok:<words>` requires a matching shell command with exit 0;
/// a non-zero exit satisfies `saw:shell:<words>` only (#1635).
#[test]
fn shell_ok_requires_zero_exit_in_native_harness() -> TestResult {
    let (_dir, at) = world("shell-ok")?;
    std::fs::write(
        at.join(".writfold/guards/need-ok.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"need-ok\"\nevent = \"pre-tool-use\"\n\
         commands = [\"git push\"]\nrequire = [\"saw:shell.ok:cargo test\"]\naction = \"deny\"\n",
    )?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let push = call(1, "run", Kind::Shell, "git push");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &push).decision,
        Decision::Deny
    );

    let empty_receipt = || Receipt {
        record: None,
        source: None,
        coverage: Coverage::Whole,
        lines: None,
    };
    let fail_test = call(2, "run", Kind::Shell, "cargo test");
    let failed = Outcome {
        pictures: Vec::new(),
        did: vec![writfold_harness::did::Did::Exit(Some(1))],
        status: Status::Error,
        text: "exit 1\n".into(),
        receipt: empty_receipt(),
    };
    policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&fail_test),
        outcome: Some(&failed),
        said: None,
    });
    let after_fail = ask(&mut policy, Site::PreTool, &push);
    assert_eq!(after_fail.decision, Decision::Deny, "{}", after_fail.reason);
    assert!(
        after_fail.reason.contains("exited 1"),
        "expected exit-code refusal, got: {}",
        after_fail.reason
    );

    let pass_test = call(3, "run", Kind::Shell, "cargo test");
    let passed = Outcome {
        pictures: Vec::new(),
        did: vec![writfold_harness::did::Did::Exit(Some(0))],
        status: Status::Ok,
        text: "ok\n".into(),
        receipt: empty_receipt(),
    };
    policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&pass_test),
        outcome: Some(&passed),
        said: None,
    });
    let after_pass = ask(&mut policy, Site::PreTool, &push);
    assert_eq!(after_pass.decision, Decision::Pass, "{}", after_pass.reason);
    Ok(())
}
