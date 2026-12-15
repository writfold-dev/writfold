//! Exercise real recorded cuts, not an already-reordered vector of steps.
mod splices;
use super::{Graph, read, read_under};
use crate::gate::receipt::{canonical, sha};
use crate::plan::{event, pin, revision::Revision, template};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const RUN: &str = "runs/r";
const PLAN: &str = "runs/r/plan";
const NOW: &str = "2026-12-15T00:00:00Z";
const CHECK: &str = "change#1/check";
const BUILD: &str = "change#1/build";
const SHIP: &str = "change#1/ship";

fn graph(root: &Path) -> Graph {
    read(root, RUN, "r")
}

fn write(root: &Path, name: &str, mut value: Value, tip: Option<&str>, entries: u64) -> Result {
    value["recorded"] = json!(NOW);
    value["run"] = json!("r");
    value["schema"] = json!(if tip.is_some() {
        event::ROUTED
    } else {
        event::SCHEMA
    });
    if let Some(route) = tip {
        value["route"] = json!(route);
    }
    value["records"] = json!({"entries":entries, "kb":"", "proposals":0});
    value["digest"] = json!(sha(canonical(&value).as_bytes()));
    fs::write(root.join(PLAN).join(name), serde_json::to_vec(&value)?)?;
    Ok(())
}

fn snapshot(root: &Path, name: &str, steps: &[&str]) -> Result<Value> {
    let text = format!("schema = \"writfold-plan/1\"\nname = \"{name}\"\nsteps = {steps:?}\n");
    let digest = template::digest(text.as_bytes());
    let file = format!("{}.toml", digest.trim_start_matches("sha256:"));
    fs::write(root.join(PLAN).join(event::TEMPLATES).join(file), text)?;
    Ok(json!({"name":name,"source":name,"digest":digest}))
}

fn policy(root: &Path, mut value: Value) -> Result {
    value["schema"] = json!(pin::SCHEMA);
    value["recorded"] = json!(NOW);
    value["run"] = json!("r");
    value["digest"] = json!(sha(canonical(&value).as_bytes()));
    let bytes = serde_json::to_vec(&value)?;
    let path = pin::path(RUN, value["seq"].as_u64().ok_or("seq")?, &bytes);
    fs::write(root.join(path), bytes)?;
    Ok(())
}

fn revise(root: &Path, g: &Graph, paths: &[&str]) -> Result<PathBuf> {
    let (name, bytes) = Revision {
        parent: g.parent.clone().ok_or("no parent")?,
        previous: g.tip.clone(),
        policy: g.policy_cut,
        steps: paths.iter().map(|s| (*s).into()).collect(),
        by: "owner".into(),
        reason: "reproduce first".into(),
        recorded: NOW.into(),
        digest: String::new(),
    }
    .encode("r")?;
    let path = root.join(PLAN).join(name);
    fs::write(&path, bytes)?;
    Ok(path)
}

#[cfg(test)]
fn fixture(name: &str, test: impl FnOnce(&Path, &Graph) -> Result) -> Result {
    let root = std::env::temp_dir().join(format!("plan-replay-{name}-{}", std::process::id()));
    fs::create_dir(&root)?;
    fs::create_dir_all(root.join(PLAN).join(event::TEMPLATES))?;
    fs::create_dir(root.join(RUN).join(pin::DIR))?;
    let t = snapshot(
        &root,
        "change",
        &["start:", "build:", "check: unit premise=TASK-1", "ship:"],
    )?;
    let file = "splice-change.1.json";
    write(
        &root,
        file,
        json!({"event":"splice","parent":"","ordinal":1,"template":t}),
        None,
        1,
    )?;
    policy(
        &root,
        json!({"seq":1,"kind":"set","covers":[file],
        "gates":[{"gate":"unit","definition":sha(b"unit")}],
        "required":{"source":".writfold/plans/required.toml","digest":"absent","unskippable":[]}}),
    )?;
    done(&root, "change#1/start", None)?;
    let initial = graph(&root);
    assert!(initial.pinned, "{initial:?}");
    revise(&root, &initial, &[CHECK, BUILD, SHIP])?;
    let result = test(&root, &initial);
    fs::remove_dir_all(root)?;
    result
}

fn done(root: &Path, path: &str, tip: Option<&str>) -> Result {
    let name = format!("done-{}.json", event::encode(path));
    let mut value = json!({"event":"done","node":path,"met":[]});
    if path == CHECK {
        value["met"] = json!([{"gate":"unit", "standing":"satisfied",
            "definition":sha(b"unit"), "content":sha(b"source"),
            "evidence":"runs/r/gates/unit.json"}]);
        value["premises"] = json!([{"record":"TASK-1", "path":"tickets/task-1.md",
            "blob":"a".repeat(40)}]);
    }
    write(root, &name, value, tip, if tip.is_some() { 3 } else { 2 })
}

#[cfg(test)]
fn blocked(root: &Path) {
    let g = graph(root);
    assert!(
        g.steps.is_empty() && g.parent.is_none() && !g.invalid.is_empty(),
        "{g:?}"
    );
    assert!(
        g.resolved()
            .is_err_and(|e| e.exit_code() == 3 && e.to_string().contains("revision"))
    );
}

#[test]
fn later_closes_and_locks_do_not_rewrite_an_earlier_cut() -> Result {
    fixture("cuts", |root, original| {
        let first = graph(root);
        first.resolved()?;
        assert_ne!(first.parent, original.parent);
        assert_eq!(first.revisions[0].2, [BUILD, CHECK, SHIP]);
        done(root, CHECK, first.tip.as_deref())?;
        let closed = graph(root);
        assert_ne!(closed.parent, first.parent);
        revise(root, &closed, &[SHIP, BUILD])?;
        let alternate = read_under(root, RUN, "r", &["change".into()]);
        alternate.resolved()?;
        assert!(alternate.steps.iter().all(|s| s.locked));
        policy(
            root,
            json!({"seq":2,"kind":"repin","covers":[],"reason":"lock root","by":"owner",
            "gates":[{"gate":"unit","definition":sha(b"unit")}],
            "required":{"source":".writfold/plans/required.toml","digest":sha(b"required"),"unskippable":["change"]}}),
        )?;
        let g = graph(root);
        g.resolved()?;
        assert_eq!(g.policy_cut, 2);
        assert_eq!(g.revisions[1].2, [BUILD, SHIP]);
        assert_eq!(g.current(), Some(2));
        assert_eq!(g.steps[2].path, SHIP);
        assert!(g.steps.iter().all(|s| s.locked));
        assert_eq!(g.steps[1].gates, ["unit"]);
        assert_eq!(g.steps[1].premises, ["TASK-1"]);
        assert_eq!(
            g.steps.iter().map(|s| s.begin.entries).collect::<Vec<_>>(),
            [1, 2, 3, 3]
        );
        Ok(())
    })
}

#[test]
fn no_route_from_fork_stranded_event_or_close_in_the_wrong_order() -> Result {
    fixture("broken", |root, initial| {
        let first = graph(root);
        let other = revise(root, initial, &[BUILD, SHIP, CHECK])?;
        blocked(root);
        fs::remove_file(other)?;
        for tip in [None, first.tip.as_deref(), Some(sha(b"missing").as_str())] {
            done(root, BUILD, tip)?;
            blocked(root);
        }
        let rev = root.join(&first.revisions[0].0);
        fs::remove_file(rev)?;
        blocked(root);
        Ok(())
    })
}

#[test]
fn misfiled_revision_and_symlinked_snapshot_cannot_disappear_into_legacy() -> Result {
    fixture("alias", |root, _| {
        let first = graph(root);
        let rev = root.join(&first.revisions[0].0);
        let alias = root.join(PLAN).join("other.json");
        fs::rename(&rev, &alias)?;
        blocked(root);
        fs::rename(alias, rev)?;
        let templates = root.join(PLAN).join(event::TEMPLATES);
        let target = root.join("elsewhere");
        fs::rename(&templates, &target)?;
        std::os::unix::fs::symlink(target, templates)?;
        blocked(root);
        Ok(())
    })
}

#[test]
fn unsafe_digest_does_not_reach_the_snapshot_reader() -> Result {
    let mut event = json!({
        "event":"splice", "parent":"", "ordinal":1, "run":"r", "recorded":NOW,
        "schema":event::SCHEMA, "records":{"entries":0,"kb":"","proposals":0},
        "template":{"name":"change", "source":"change", "digest":"sha256:../elsewhere"},
    });
    event["digest"] = json!(sha(canonical(&event).as_bytes()));
    let name = "splice-change.1.json";
    let text = serde_json::to_string(&event)?;
    event::parse(&text, "r", name)?;
    let called = std::cell::Cell::new(false);
    let g = super::fold("r", PLAN, vec![(name.into(), text)], &|_| {
        called.set(true);
        None
    });
    assert!(!called.get());
    assert_eq!(g.invalid.len(), 1);
    Ok(())
}
