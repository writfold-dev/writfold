//! Explicit, offline consuming operation over prepared Core records (#146).
mod agent_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
#[path = "agent_read/pinned.rs"]
mod pinned;
mod support;

use agent_support::{PLAN, TOOL, prepare, setup};
use helpers::{RUN, put, set};
use support::{TestResult, World, git};
use writfold_core::guard::Fact::{Met, Unknown, Unmet};
use writfold_kb::agents::check_read;
use writfold_kb::agents::read::{Binding, Fault, Identity, Observed, Pending, Target, bind_read};
use writfold_kb::workspace::{GitTool, discover};

const READ: &str = "contract = \"repo.read/1\"\n";
const PATH: &str = ".writfold/tools/repo.read.toml";
const INPUT: &[u8] = br#"{"path":"config","lines":1}"#;
const OUTPUT: &[u8] = br#"{"text":"fallback=50\n","begin":0,"end":12,"size":30,"limit":"lines"}"#;
const WRONG: &[u8] = br#"{"text":"fallback=5\n","begin":0,"end":11,"size":30,"limit":"lines"}"#;
const ID: Identity = Identity {
    attempt: [1; 16],
    identity: [2; 32],
    build: [3; 32],
};

fn exercise(test: impl FnOnce(&World, &Target<'_>, &Binding) -> TestResult) -> TestResult {
    let w = setup()?;
    put(&w, PATH, &format!("{TOOL}{READ}"))?;
    put(
        &w,
        ".writfold/deliveries/review.toml",
        "schema = \"writfold-delivery-mode/1\"\nmode = \"review\"\nchecks = [\"invocation.bound\"]\nagent = \"reviewer\"\n",
    )?;
    put(
        &w,
        ".writfold/plans/claims-review.toml",
        &PLAN.replace("pr-comment", "review"),
    )?;
    let (msg, exit) = set(&w, "claims-review")?;
    assert_eq!(exit, 0, "{msg}");
    let (msg, exit) = prepare(&w, "pkg")?;
    assert_eq!(exit, 0, "{msg}");
    let package = w.base.join("pkg");
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(package.join("invocation.json"))?)?;
    let target = Target {
        workspace: &discover(Some(&w.kb), &w.base)?,
        git: &GitTool::locate()?,
        repo: &w.code,
        package: &package,
        run: RUN,
        step: record["step"].as_str().ok_or("no step")?,
        invocation: record["id"].as_str().ok_or("no id")?,
    };
    let binding = bind_read(&target).map_err(|f| format!("initial binding: {f:?}"))?;
    assert_eq!(
        binding.commit().as_str(),
        git(&w.code, &["rev-parse", "HEAD"])?
    );
    test(&w, &target, &binding)
}

#[test]
fn replay_compares_both_independent_captures_and_both_retained_frames() -> TestResult {
    exercise(|_, target, binding| {
        let pending = Pending::capture(binding, ID, INPUT);
        let observed = Observed::capture(binding, ID, INPUT, OUTPUT);
        let check = |entry, input, output| check_read(target, &pending, entry, input, output);
        let valid = check(Some(&observed), Some(INPUT), Some(OUTPUT));
        assert_eq!(valid.verdict, Met, "{valid:?}");
        assert_eq!(valid.first, None);
        for different in [
            Identity {
                attempt: [2; 16],
                ..ID
            },
            Identity {
                identity: [4; 32],
                ..ID
            },
            Identity {
                build: [5; 32],
                ..ID
            },
        ] {
            let other = Observed::capture(binding, different, INPUT, OUTPUT);
            let wrong = check_read(target, &pending, Some(&other), Some(INPUT), Some(OUTPUT));
            assert_eq!(wrong.facts.attempt, Unmet);
            assert_eq!(wrong.verdict, Unmet);
        }
        let other = br#"{ "path":"config","lines":1}"#;
        let swapped = Observed::capture(binding, ID, other, OUTPUT);
        assert_eq!(
            check(Some(&swapped), Some(INPUT), Some(OUTPUT))
                .facts
                .request,
            Unmet
        );
        assert_eq!(
            check(Some(&observed), Some(other), Some(OUTPUT))
                .facts
                .request,
            Unmet
        );
        assert_eq!(
            check(Some(&observed), Some(INPUT), Some(WRONG)).facts.reply,
            Unmet
        );
        assert_eq!(check(None, Some(INPUT), Some(OUTPUT)).verdict, Unknown);
        assert_eq!(check(Some(&observed), None, Some(OUTPUT)).verdict, Unknown);
        assert_eq!(check(Some(&observed), Some(INPUT), None).verdict, Unknown);
        assert_eq!(check(None, Some(INPUT), Some(b"bad")).verdict, Unmet);
        Ok(())
    })
}

#[test]
fn self_consistent_wrong_bytes_are_not_fidelity_but_bad_grammar_never_passes() -> TestResult {
    exercise(|_, target, binding| {
        for (request, reply, expected) in [
            (INPUT, WRONG, Met),
            (INPUT, br#"{"error":"absent"}"#, Met),
            (br#"{"path":".."}"#, OUTPUT, Unmet),
            (INPUT, br#"{"validated":true}"#, Unmet),
            (INPUT, br#"{"error":"absent","error":"absent"}"#, Unmet),
        ] {
            let pending = Pending::capture(binding, ID, request);
            let observed = Observed::capture(binding, ID, request, reply);
            let result = check_read(
                target,
                &pending,
                Some(&observed),
                Some(request),
                Some(reply),
            );
            assert_eq!(result.verdict, expected, "{result:?}");
        }
        Ok(())
    })
}

#[test]
fn a_different_policy_or_a_retry_cannot_reuse_an_earlier_observation() -> TestResult {
    use writfold_kb::agents::{AgentVerb, prepare::Prepare};
    exercise(|w, target, binding| {
        let pending = Pending::capture(binding, ID, INPUT);
        let observed = Observed::capture(binding, ID, INPUT, OUTPUT);
        let inspect = || check_read(target, &pending, Some(&observed), Some(INPUT), Some(OUTPUT));
        let mode = w.kb.join(".writfold/deliveries/review.toml");
        let original = std::fs::read_to_string(&mode)?;
        std::fs::write(
            &mode,
            original.replace("invocation.bound", "claims.cited-fresh"),
        )?;
        assert_eq!(inspect().first, Some(Fault::Moved("policy")));
        std::fs::write(&mode, original)?;
        let path =
            w.kb.join(format!("runs/{RUN}/invocations/{}.json", target.invocation));
        let before = std::fs::read_to_string(&path)?;
        std::fs::write(&path, before.replacen('{', "{\"validated\":true,", 1))?;
        assert_eq!(inspect().first, Some(Fault::Malformed("invocation")));
        std::fs::write(&path, before)?;
        assert_eq!(inspect().verdict, Met);
        let retry = Prepare {
            id: "reviewer".into(),
            input: "task.md".into(),
            out: "retry".into(),
            retry_of: Some(target.invocation.into()),
            by: None,
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
            for_item: None,
        };
        let (msg, exit) = w.run(&w.request(writfold_kb::Verb::Agent(AgentVerb::Prepare(retry))))?;
        assert_eq!(exit, 0, "{msg}");
        assert_eq!(inspect().first, Some(Fault::Moved("invocation")));
        Ok(())
    })
}

#[test]
fn live_evidence_is_not_the_setup_snapshot() -> TestResult {
    exercise(|w, target, binding| {
        let pending = Pending::capture(binding, ID, INPUT);
        let observed = Observed::capture(binding, ID, INPUT, OUTPUT);
        let inspect =
            |t: &Target<'_>| check_read(t, &pending, Some(&observed), Some(INPUT), Some(OUTPUT));
        assert_ne!(
            inspect(&Target {
                run: "not-this-run",
                ..*target
            })
            .verdict,
            Met
        );
        assert_ne!(
            inspect(&Target {
                step: "not-this-step",
                ..*target
            })
            .verdict,
            Met
        );
        let (msg, exit) = prepare(w, "other")?;
        assert_eq!(exit, 0, "{msg}");
        let other = w.base.join("other");
        let record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(other.join("invocation.json"))?)?;
        let second = Target {
            invocation: record["id"].as_str().ok_or("no id")?,
            package: &other,
            ..*target
        };
        assert_eq!(inspect(&second).facts.invocation, Unmet);
        assert_eq!(
            inspect(&Target {
                package: &other,
                ..*target
            })
            .facts
            .package,
            Unmet
        );
        let task = target.package.join("input");
        let original = std::fs::read(&task)?;
        std::fs::write(&task, b"another task")?;
        assert_eq!(inspect(target).facts.package, Unmet);
        std::fs::remove_file(&task)?;
        assert_eq!(inspect(target).verdict, Unknown);
        std::os::unix::fs::symlink(other.join("input"), &task)?;
        assert_eq!(inspect(target).verdict, Unknown);
        std::fs::remove_file(&task)?;
        std::fs::write(&task, original)?;
        put(w, PATH, TOOL)?;
        let removed = inspect(target);
        assert_eq!(removed.first, Some(Fault::Moved("closure")));
        assert_eq!(removed.facts.profile, Unmet);
        assert_eq!(bind_read(target), Err(Fault::Unsupported("contract")));
        std::fs::remove_file(w.kb.join(PATH))?;
        assert_eq!(inspect(target).facts.profile, Unknown);
        put(w, PATH, &format!("{TOOL}{READ}"))?;
        assert_eq!(inspect(target).verdict, Met);
        git(&w.code, &["commit", "--allow-empty", "-m", "new subject"])?;
        assert_eq!(inspect(target).facts.subject, Unmet);
        Ok(())
    })
}
