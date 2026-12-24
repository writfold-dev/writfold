//! A hook and the build of the index (#1226, #1229). A hook has seconds
//! and a build may take longer, so a hook builds no index, waits half a
//! second at most for a process that builds one, and says which of the
//! two kept it from reading. An index that is there is read whoever
//! builds beside it.
mod support;

use std::time::{Duration, Instant};
use support::index::{damage, dir, index_files, leftovers};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::index::lock::{self, Wait};
use writfold_kb::index::place::Place;
use writfold_kb::workspace::discover;

fn session_start(w: &World) -> TestResult<String> {
    let input = serde_json::json!({"session_id": "s-build", "hook_event_name": "SessionStart",
                                   "source": "startup", "cwd": w.code});
    let env = writfold_kb::hook::HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.kb.clone(),
        now: Some(NOW),
    };
    let out = writfold_kb::hook::run("session-start", &input.to_string(), &env);
    let value: serde_json::Value = serde_json::from_str(&out.stdout)
        .map_err(|e| format!("{e}: {} / {}", out.stdout, out.stderr))?;
    Ok(value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .ok_or("no additionalContext")?
        .to_owned())
}

fn lookup(w: &World) -> TestResult<String> {
    let ws = discover(None, &w.kb)?;
    let looked = writfold_kb::hook::prompt::lookup(&ws, &w.code, NOW, "what is HBR-101 about?", 5)
        .ok_or("no lookup")?;
    assert_eq!(looked.done, Vec::<String>::new());
    Ok(looked.context)
}

/// A KB with a current run and no index.
fn unbuilt() -> TestResult<(World, Place)> {
    let w = world(&[])?;
    std::fs::create_dir_all(dir(&w))?;
    writfold_kb::runs::set_current(&dir(&w), "run-build")?;
    let ws = discover(None, &w.kb)?;
    let place = Place::of(ws.repo.as_ref().ok_or("no repository")?)?;
    Ok((w, place))
}

fn brief(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Brief {
        project: None,
        all: false,
    }))
}

#[test]
fn a_hook_builds_no_index_and_says_there_is_none() -> TestResult {
    let (w, _place) = unbuilt()?;
    let start = session_start(&w)?;
    let said = "Writfold KB brief, current run and plan: not read, there is no index yet, and a \
                hook builds none: `writfold kb brief` and `writfold kb resume` to look";
    assert!(start.contains(said), "{start}");
    // One line says it: the parts that read the index are left out.
    assert!(
        !start.contains("Named here") && !start.contains("Citations:"),
        "{start}"
    );
    let looked = lookup(&w)?;
    assert!(
        looked.contains("not looked up: HBR-101, there is no index yet, and a hook builds none"),
        "{looked}"
    );
    assert_eq!(index_files(&w)?, Vec::<String>::new(), "a hook built");
    assert_eq!(leftovers(&w)?, Vec::<String>::new());
    // The command the line names builds it, and the hook then reads it.
    let (text, exit) = brief(&w)?;
    assert!(matches!(exit, 0 | 2), "{exit}: {text}");
    let start = session_start(&w)?;
    assert!(
        start.contains("Writfold KB brief (`writfold kb brief`)") && !start.contains("not read"),
        "{start}"
    );
    Ok(())
}

#[test]
fn a_hook_waits_half_a_second_for_a_builder_and_names_it() -> TestResult {
    let (w, place) = unbuilt()?;
    let Wait::Held(held) =
        lock::acquire(&place.build_lock(), "rebuild", Duration::ZERO, &|| false)?
    else {
        return Err("the build lock is not free".into());
    };
    let started = Instant::now();
    let start = session_start(&w)?;
    // Far below the command's bound for a builder (100 s) and the hook's
    // own deadline (20 s): one brief wait, and nothing asked after it.
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    let by = format!(
        "the index is being built by pid {} (rebuild, ",
        std::process::id()
    );
    for said in [
        format!("Writfold KB brief, current run and plan: not read, {by}"),
        format!("Citations: not looked at, {by}"),
        format!("Named here: not looked up, {by}"),
    ] {
        assert!(start.contains(&said), "{said}\n{start}");
    }
    let looked = lookup(&w)?;
    assert!(
        looked.contains(&format!("not looked up: HBR-101, {by}")),
        "{looked}"
    );
    assert_eq!(index_files(&w)?, Vec::<String>::new(), "a hook built");
    drop(held);
    // The builder is gone and left nothing: there is no index, as before.
    let start = session_start(&w)?;
    assert!(start.contains("there is no index yet"), "{start}");
    Ok(())
}

/// A verify or a rebuild holds the build lock for as long as it runs: a
/// hook reads the index that is there, fresh or refreshed, meanwhile.
#[test]
fn a_hook_reads_the_index_there_is_while_another_is_built() -> TestResult {
    let (w, place) = unbuilt()?;
    let (text, exit) = brief(&w)?;
    assert!(matches!(exit, 0 | 2), "{exit}: {text}");
    let Wait::Held(held) = lock::acquire(&place.build_lock(), "verify", Duration::ZERO, &|| false)?
    else {
        return Err("the build lock is not free".into());
    };
    for edit in ["", "\nA line more.\n"] {
        let file = w.kb.join("harbor/README.md");
        std::fs::write(&file, std::fs::read_to_string(&file)? + edit)?;
        let start = session_start(&w)?;
        assert!(
            start.contains("Writfold KB brief (`writfold kb brief`)")
                && !start.contains("being built")
                && !start.contains("not read"),
            "{start}"
        );
    }
    drop(held);
    Ok(())
}

/// A hook repairs no index either (#1223): a rebuild is a command's to
/// make. It says that it could not read, and the next command rebuilds.
#[test]
fn a_hook_rebuilds_no_damaged_index() -> TestResult {
    let (w, _place) = unbuilt()?;
    let (text, exit) = brief(&w)?;
    assert!(matches!(exit, 0 | 2), "{exit}: {text}");
    let file = w.index()?;
    damage(&file, "records")?;
    let looked = lookup(&w)?;
    assert!(
        looked.contains("not looked up: HBR-101, the index could not be read"),
        "{looked}"
    );
    assert_eq!(w.index()?, file, "a hook rebuilt the index");
    assert_eq!(index_files(&w)?.len(), 1);
    let (text, exit) = w.run(&w.request(Verb::Find {
        text: "HBR-101".into(),
        filter: writfold_kb::verbs::find::Filter::default(),
        signatures: false,
    }))?;
    assert_eq!(exit, 0, "{text}");
    assert_ne!(w.index()?, file, "the command rebuilt nothing");
    Ok(())
}

/// An index this version cannot read has to be built again, which a hook
/// does not do: it says so, and the next command builds.
#[test]
fn a_hook_says_that_the_index_has_to_be_built_again() -> TestResult {
    let (w, _place) = unbuilt()?;
    let (text, exit) = brief(&w)?;
    assert!(matches!(exit, 0 | 2), "{exit}: {text}");
    let file = w.index()?;
    std::fs::write(&file, "not an index\n")?;
    let start = session_start(&w)?;
    assert!(
        start.contains("the index has to be built again, and a hook builds none"),
        "{start}"
    );
    assert_eq!(w.index()?, file, "a hook rebuilt the index");
    let (text, exit) = brief(&w)?;
    assert!(matches!(exit, 0 | 2), "{exit}: {text}");
    assert_ne!(w.index()?, file, "the command built nothing");
    assert!(session_start(&w)?.contains("kb="));
    Ok(())
}
