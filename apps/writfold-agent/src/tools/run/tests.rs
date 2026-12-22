//! The contained command against canaries: no write without a grant, never
//! to `.git` or `.writfold/`, the home directory hidden, no network unless
//! granted, every descendant stopped at the timeout, and an exit that is
//! never a gate result. Skipped where containment is unavailable, which is
//! exactly where `run` refuses.
use super::*;
use guarded::Guarded;
use writfold_harness::id::{AgentId, CallId};
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), String>;

fn tree(name: &str) -> Result<(Dir, PathBuf), String> {
    let at = Dir::new(&format!("run-{name}")).map_err(|e| e.to_string())?;
    for dir in ["src", ".git", ".writfold"] {
        std::fs::create_dir_all(at.join(dir)).map_err(|e| e.to_string())?;
    }
    std::fs::write(at.join(".git/HEAD"), "ref: refs/heads/main\n").map_err(|e| e.to_string())?;
    let canon = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
    Ok((at, canon))
}

fn tool(name: &str) -> Result<Guarded<Run>, String> {
    let (dir, tree) = tree(name)?;
    let run = Run {
        trees: Default::default(),
        kb: tree.clone(),
        tree,
        held: crate::tools::SESSION_GRANTS,
        seen: Seen::default(),
        retained: crate::tools::Retained::default(),
        stops: Arc::default(),
        known: Default::default(),
        roots: Default::default(),
        approvals: Default::default(),
        session: "s1".into(),
    };
    Ok(Guarded::new(run, dir))
}

fn call(line: &str, args: serde_json::Value) -> Call {
    Call {
        net: false,
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "run".into(),
        kind: Kind::Shell,
        subject: line.into(),
        args: args.to_string(),
    }
}

fn contained() -> bool {
    let here = sandbox::available();
    if !here {
        eprintln!("containment is unavailable here; run refuses, so these canaries are skipped");
    }
    here
}

#[test]
fn nothing_is_written_without_a_grant_and_never_to_git_or_writfold() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("write")?;
    let denied = run.run(
        &call("echo x > src/new.rs", serde_json::json!({})),
        &mut |_| {},
    );
    assert!(!run.tree.join("src/new.rs").exists(), "{}", denied.text);
    assert!(
        denied.text.contains("changed nothing on disk"),
        "{}",
        denied.text
    );
    let wrote = run.run(
        &call("echo x > src/new.rs", serde_json::json!({"write": true})),
        &mut |_| {},
    );
    assert!(run.tree.join("src/new.rs").exists(), "{}", wrote.text);
    assert!(
        wrote.text.contains("changed 1 file: src/new.rs"),
        "{}",
        wrote.text
    );
    assert_eq!(run.seen.generation(&run.tree.join("src/new.rs")), 1);
    let line = "echo x > .git/HEAD; echo y > .writfold/policy.toml";
    let reserved = run.run(&call(line, serde_json::json!({"write": true})), &mut |_| {});
    let head = std::fs::read_to_string(run.tree.join(".git/HEAD")).map_err(|e| e.to_string())?;
    assert_eq!(head, "ref: refs/heads/main\n", "{}", reserved.text);
    assert!(
        !run.tree.join(".writfold/policy.toml").exists(),
        "{}",
        reserved.text
    );
    Ok(())
}

#[test]
fn the_home_directory_is_hidden_and_the_network_needs_a_grant() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("home")?;
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let listed = run.run(
        &call(&format!("ls -A {home} | wc -l"), serde_json::json!({})),
        &mut |_| {},
    );
    assert!(listed.text.starts_with("0\n"), "{}", listed.text);
    let net = run.run(
        &call("true", serde_json::json!({"network": true, "why": "fetch"})),
        &mut |_| {},
    );
    assert_eq!(net.status, Status::Error);
    assert!(net.text.contains("no network grant"), "{}", net.text);
    Ok(())
}

#[test]
fn every_rung_above_standing_needs_a_reason_and_an_approval_that_is_not_wired() -> TestResult {
    let run = tool("ladder")?;
    let ask = |args: serde_json::Value| run.run(&call("true", args), &mut |_| {});
    for args in [
        serde_json::json!({"network": true}),
        serde_json::json!({"read": ["/usr"]}),
        serde_json::json!({"outside": true}),
    ] {
        let why = ask(args);
        assert_eq!(why.status, Status::Error);
        assert!(
            why.text.contains("needs \"why\"") && why.text.contains("next:"),
            "{}",
            why.text
        );
    }
    for (args, wanted) in [
        (
            serde_json::json!({"read": ["/usr"], "why": "look"}),
            "names folders",
        ),
        (
            serde_json::json!({"write": ["/tmp"], "why": "look"}),
            "names folders",
        ),
        (
            serde_json::json!({"outside": true, "why": "no bwrap"}),
            "outside the sandbox",
        ),
    ] {
        let refused = ask(args);
        assert_eq!(refused.status, Status::Error);
        assert!(refused.text.contains(wanted), "{}", refused.text);
        assert!(
            refused.text.contains("approval of this exact call"),
            "{}",
            refused.text
        );
        assert!(refused.text.contains("next:"), "{}", refused.text);
    }
    Ok(())
}

#[test]
fn a_folder_an_approval_adds_is_bound_read_only_or_writable_as_asked() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("bind")?;
    let named = |what: &str| -> Result<(Dir, PathBuf), String> {
        let at = Dir::new(&format!("folder-{what}")).map_err(|e| e.to_string())?;
        std::fs::write(at.join("there"), "x\n").map_err(|e| e.to_string())?;
        let canon = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
        Ok((at, canon))
    };
    let ((_look_guard, look), (_change_guard, change)) = (named("look")?, named("change")?);
    let more = sandbox::Folders {
        read: vec![look.clone()],
        write: vec![change.clone()],
    };
    let line = format!(
        "cat {l}/there; echo y > {l}/new; echo z > {c}/new; cat {c}/new",
        l = look.display(),
        c = change.display()
    );
    let mut command = sandbox::command(
        &run.tree,
        &run.kb,
        sandbox::Program::Shell(&line),
        (false, false),
        (&more, &Default::default()),
        "s1",
    );
    let out = command.output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.starts_with("x\n") && text.ends_with("z\n"), "{text}");
    assert!(!look.join("new").exists(), "a read-only folder was written");
    assert!(change.join("new").exists());
    assert!(sandbox::resolve("relative/dir", None).is_err());
    assert!(sandbox::resolve("/usr/../etc", None).is_err());
    assert!(sandbox::resolve("/", None).is_err());
    Ok(())
}

#[test]
fn a_timeout_stops_every_descendant_and_an_exit_is_never_a_gate_result() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("timeout")?;
    let line = "sleep 4243 & sleep 4243; echo never";
    let slow = run.run(
        &call(line, serde_json::json!({"timeout_s": 1})),
        &mut |_| {},
    );
    assert_eq!(slow.status, Status::Error);
    assert!(
        slow.text.contains("timed out") && !slow.text.contains("never"),
        "{}",
        slow.text
    );
    std::thread::sleep(Duration::from_millis(300));
    let left = std::process::Command::new("pgrep")
        .args(["-f", "sleep 4243"])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(left.stdout.is_empty(), "a descendant outlived the timeout");
    let pass = run.run(
        &call("echo 'gate unit: PASS'", serde_json::json!({})),
        &mut |_| {},
    );
    assert_eq!(pass.status, Status::Ok);
    assert_eq!(pass.receipt.record, None);
    // Said once in the tool's description, not with every result (#907).
    assert!(pass.text.ends_with("\nexit 0\nchanged nothing on disk\n"));
    for done in [&slow, &pass] {
        let told = done.did.iter().all(|did| done.text.contains(&did.words()));
        assert!(told && !done.did.is_empty(), "{done:?}");
    }
    Ok(())
}

#[test]
fn output_a_call_cut_is_retained_and_read_back_whole() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let mut run = tool("retain")?;
    run.retained = crate::tools::Retained::in_git_dir(&run.tree.join("g"), "s");
    // 100,000 numbered lines is far past what one result shows.
    let out = run.run(&call("seq 1 100000", serde_json::json!({})), &mut |_| {});
    assert!(
        out.text.contains("retained as result:1"),
        "{}",
        &out.text[out.text.len() - 300..]
    );
    assert!(
        out.text.contains("next: read result:1"),
        "{}",
        &out.text[out.text.len() - 300..]
    );
    let kept = run.retained.get(CallId(1)).ok_or("nothing retained")?;
    assert!(kept.starts_with(b"1\n2\n") && kept.ends_with(b"99999\n100000\n"));
    // Output that fits is shown whole and keeps nothing.
    let small = run.run(&call("echo hi", serde_json::json!({})), &mut |_| {});
    assert!(!small.text.contains("retained"), "{}", small.text);
    Ok(())
}

#[test]
fn a_stop_ends_the_command_and_every_descendant_and_reports_the_changes_as_unknown() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("cancel")?;
    let line = "echo x > src/part.rs; sleep 4244 & sleep 4244; echo never";
    let asked = call(line, serde_json::json!({"write": true, "timeout_s": 600}));
    // The supervisor's thread holds a handle and stops the call once the
    // command is really running.
    let (stops, part) = (Arc::clone(&run.stops), run.tree.join("src/part.rs"));
    let supervisor = std::thread::spawn(move || {
        let started = Instant::now();
        while !part.exists() && started.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        stops.stop(CallId(1));
    });
    let stopped = run.run(&asked, &mut |_| {});
    supervisor.join().map_err(|why| {
        format!(
            "the supervisor panicked: {}",
            crate::live::panic_text(&*why)
        )
    })?;
    assert_eq!(stopped.status, Status::Error);
    assert!(
        stopped.text.contains("stopped by the operator") && !stopped.text.contains("never"),
        "{}",
        stopped.text
    );
    assert!(stopped.text.contains("changes unknown"), "{}", stopped.text);
    std::thread::sleep(Duration::from_millis(300));
    let left = std::process::Command::new("pgrep")
        .args(["-f", "sleep 4244"])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(left.stdout.is_empty(), "a descendant outlived the stop");
    Ok(())
}

#[test]
fn the_end_of_a_long_output_is_kept_and_the_rows_stream_while_it_runs() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("end")?;
    let line = "seq 1 20000; sleep 0.3; echo the-failure-is-here >&2; echo last-line";
    let mut shown = String::new();
    let long = run.run(&call(line, serde_json::json!({})), &mut |rows| {
        shown.push_str(rows);
    });
    assert!(long.text.starts_with("1\n2\n"), "{}", &long.text[..20]);
    assert!(
        long.text.contains("20000\n"),
        "the end of the stream is gone"
    );
    assert!(long.text.contains("last-line"), "{}", long.text);
    assert!(long.text.contains("bytes left out here"), "{}", long.text);
    assert!(long.text.contains("the-failure-is-here"), "{}", long.text);
    // Display only: what streamed is the output, not the record.
    assert!(shown.contains("last-line") && shown.contains("the-failure-is-here"));
    Ok(())
}

#[test]
fn malformed_arguments_are_refused_and_nothing_runs() -> TestResult {
    let run = tool("args")?;
    for bad in [
        r#"{"write": "yes"}"#,
        r#"{"timeout_s": "5"}"#,
        r#"{"net": true}"#,
    ] {
        let mut asked = call("echo ran > src/ran.rs", serde_json::json!({}));
        asked.args = bad.into();
        let refused = run.run(&asked, &mut |_| {});
        assert_eq!(refused.status, Status::Error, "{bad}");
        assert!(refused.text.starts_with("error:"), "{}", refused.text);
        assert!(!run.tree.join("src/ran.rs").exists());
    }
    Ok(())
}

#[test]
fn a_change_made_between_two_commands_is_never_attributed_to_the_second() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("between")?;
    let first = run.run(&call("true", serde_json::json!({})), &mut |_| {});
    assert!(
        first.text.contains("changed nothing on disk"),
        "{}",
        first.text
    );
    // Someone else, not this session, changes the tree.
    std::fs::write(run.tree.join("src/outside.rs"), "x").map_err(|e| e.to_string())?;
    let second = run.run(&call("true", serde_json::json!({})), &mut |_| {});
    assert_eq!(second.status, Status::Ok, "{}", second.text);
    assert!(!second.text.contains("violation"), "{}", second.text);
    assert!(second.text.contains("cause is unknown"), "{}", second.text);
    assert!(
        !second.text.contains("changed nothing on disk"),
        "{}",
        second.text
    );
    Ok(())
}

/// Measurement, not a check (#536): what one command's inventory costs on a
/// real tree, walked twice (before and after) against once (after, the
/// before standing from the last command). Run with
/// `WRITFOLD_MEASURE_TREE=<tree with a built target/> cargo test --release -p writfold-agent
/// -- --nocapture measure_the_inventory`; note the machine's load. Without the
/// variable it does nothing.
#[test]
fn measure_the_inventory_saving() -> TestResult {
    let Some(root) = std::env::var_os("WRITFOLD_MEASURE_TREE") else {
        return Ok(());
    };
    let root = PathBuf::from(root);
    let walk = || {
        let at = Instant::now();
        let inventory = inventory::take(&root);
        (at.elapsed(), inventory)
    };
    let mut times: Vec<Duration> = Vec::new();
    let mut last = None;
    for _ in 0..7 {
        let (took, inventory) = walk();
        times.push(took);
        last = Some(inventory);
    }
    times.sort();
    let inventory = last.ok_or("no walk")?;
    let median = times[times.len() / 2];
    let known = inventory::Known::default();
    let kept = Arc::new(inventory);
    known.keep(Arc::clone(&kept), 0);
    let at = Instant::now();
    let (_, cached) = known.before(&root, 0, true);
    let cheap = at.elapsed();
    eprintln!(
        "entries {} complete {} | one walk: median {median:?} (min {:?}, max {:?}) | \
         before: two walks ~ {:?}, after: one walk + cached before ({cached}) {cheap:?} ~ {:?}",
        kept.entries.len(),
        kept.complete,
        times[0],
        times[times.len() - 1],
        median * 2,
        median + cheap,
    );
    Ok(())
}

mod approval;
mod argv;
mod guarded;
mod linked;
mod reported;
mod roots_and_stops;
mod seccomp_canaries;
mod session_env;

/// A folder that holds the home folder would show it.
#[test]
fn home_and_what_holds_it_are_no_folders_to_bind() -> std::io::Result<()> {
    let up =
        std::fs::canonicalize(std::env::temp_dir())?.join(format!("wf-h-{}", std::process::id()));
    let home = up.join("u");
    std::fs::create_dir_all(home.join("src"))?;
    let named = |path: &std::path::Path| sandbox::resolve(&path.display().to_string(), Some(&home));
    assert!(named(&home).is_err() && named(&up).is_err());
    assert!(named(&home.join("src")).is_ok());
    std::fs::remove_dir_all(up)
}
