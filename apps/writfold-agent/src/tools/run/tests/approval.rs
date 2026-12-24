//! An approved call runs its rung once, an approval names its call, and an
//! approved open run says what it was (#547).
use super::*;
use writfold_harness::id::CallId;
use writfold_runtime::testdir::Dir;

fn named_dir(what: &str) -> Result<(Dir, PathBuf), String> {
    let at = Dir::new(&format!("appr-{what}")).map_err(|e| e.to_string())?;
    std::fs::write(at.join("there"), "x\n").map_err(|e| e.to_string())?;
    let canon = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
    Ok((at, canon))
}

/// What the engine's dispatch certifies is the operator's approval of this
/// exact call: without it a rung above standing is refused; with it the
/// call runs once, and the approval is spent.
#[test]
fn an_approved_call_runs_its_rung_once_and_a_call_nobody_approved_does_not() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("approved")?;
    let (_guard, folder) = named_dir("look")?;
    let line = format!("cat {}/there", folder.display());
    let args = serde_json::json!({"read": [folder.display().to_string()], "why": "look"});
    let asked = call(&line, args);
    let refused = run.run_given(&asked, &mut |_| {});
    assert_eq!(refused.status, Status::Error, "{}", refused.text);
    run.approve(&asked);
    let ran = run.run_given(&asked, &mut |_| {});
    assert!(ran.text.starts_with("x\n"), "{}", ran.text);
    let again = run.run_given(&asked, &mut |_| {});
    assert_eq!(
        again.status,
        Status::Error,
        "an approval is spent: {}",
        again.text
    );
    Ok(())
}

/// An approval is for one call: another call's id is not covered.
#[test]
fn an_approval_names_its_call() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("names")?;
    let (_guard, folder) = named_dir("names")?;
    let line = format!("cat {}/there", folder.display());
    let args = serde_json::json!({"read": [folder.display().to_string()], "why": "look"});
    let mut other = call(&line, args);
    other.id = CallId(2);
    run.approve(&call(&line, serde_json::json!({})));
    let refused = run.run_given(&other, &mut |_| {});
    assert_eq!(refused.status, Status::Error, "{}", refused.text);
    Ok(())
}

/// An approved open run is not in the sandbox, says so, and says that what
/// it changed outside the work tree was not observed; the whole of what it
/// started is stopped at the timeout.
#[test]
fn an_approved_open_run_says_it_was_not_contained_and_stops_every_descendant() -> TestResult {
    let run = tool("open")?;
    let asked = call(
        "echo here; sleep 4246 & sleep 4246",
        serde_json::json!({"outside": true, "why": "needs the login", "timeout_s": 1}),
    );
    run.approve(&asked);
    let out = run.run_given(&asked, &mut |_| {});
    assert!(out.text.contains("here"), "{}", out.text);
    assert!(out.text.contains("timed out"), "{}", out.text);
    assert!(
        out.text.contains("outside the sandbox") && out.text.contains("not observed"),
        "{}",
        out.text
    );
    assert!(
        !out.text.contains("contained by namespaces"),
        "{}",
        out.text
    );
    // No process of the run is left.
    let left = std::process::Command::new("pgrep")
        .args(["-f", "sleep 4246"])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(left.stdout.is_empty(), "a descendant survived");
    Ok(())
}

/// Outside the sandbox nothing tells the command's writes from another
/// program's (#1311): a reserved place that changed is told, nobody is
/// blamed for it and the result is no error.
#[test]
fn an_open_run_is_told_what_changed_and_never_called_a_violator() -> TestResult {
    let run = tool("open-beside")?;
    let asked = call(
        "sleep 1",
        serde_json::json!({"outside": true, "why": "needs the login"}),
    );
    run.approve(&asked);
    // Another program commits while the command, which writes nothing, runs.
    let marker = run.tree.join(".git/elsewhere");
    let other = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        std::fs::write(marker, "x")
    });
    let out = run.run_given(&asked, &mut |_| {});
    let wrote = other.join().map_err(|_panic| "the writer died")?;
    wrote.map_err(|e| e.to_string())?;
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert!(!out.text.contains("violation"), "{}", out.text);
    assert!(
        out.text.contains(
            "changed while it ran, by it or by another program: .git/elsewhere (it was not contained)\n"
        ),
        "{}",
        out.text
    );
    assert!(out.did.contains(&Did::Unattributed), "{:?}", out.did);
    assert!(
        !out.did.iter().any(|did| matches!(did, Did::Changed { .. })),
        "{:?}",
        out.did
    );
    // Its own write to a reserved place is a row all the same.
    let own = call(
        "echo x > .git/own",
        serde_json::json!({"outside": true, "why": "commits"}),
    );
    run.approve(&own);
    let out = run.run_given(&own, &mut |_| {});
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert!(
        out.text.contains("another program: .git/own"),
        "{}",
        out.text
    );
    Ok(())
}

/// A contained command that writes a repository it made itself, which its
/// binds do not guard, is still a violation.
#[test]
fn a_contained_command_through_an_unguarded_place_is_still_a_violation() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("unguarded")?;
    let line = "mkdir -p vendor/new/.git && echo x > vendor/new/.git/config";
    let out = run.run_given(&call(line, serde_json::json!({"write": true})), &mut |_| {});
    assert_eq!(out.status, Status::Error, "{}", out.text);
    assert!(out.text.contains("violation:"), "{}", out.text);
    Ok(())
}
