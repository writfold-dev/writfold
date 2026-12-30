use super::*;

#[test]
fn resolve_actor_counts_each_actors_own_records() -> Result<(), String> {
    let dir = writfold_runtime::testdir::Dir::new("ledger-actor").map_err(|e| e.to_string())?;
    let path = dir.join("s.jsonl");
    let make = |actor: &str, subject: &str| {
        let mut ev = SiteEvent::new(Kind::Tool, "harness:writfold-agent");
        ev.event = "post-tool";
        ev.session = Some("s".into());
        ev.actor = actor.to_owned();
        ev.tool = "read".into();
        ev.subject = Some(subject.into());
        line(&ev, 100, "harness:writfold-agent", &dir)
    };
    append(&path, &make("main/c0", "a.rs"))?;
    append(&path, &make("main/c0", "b.rs"))?;
    append(&path, &make("main/c1", "c.rs"))?;
    append(&path, &make("main/c0", "d.rs"))?;
    append(&path, &make("main/c1", "e.rs"))?;
    assert_eq!(
        resolve_actor(&path, "main/c1", 1).map(|l| l.subject),
        Some("c.rs".into())
    );
    assert_eq!(
        resolve_actor(&path, "main/c1", 2).map(|l| l.subject),
        Some("e.rs".into())
    );
    assert_eq!(resolve_actor(&path, "main/c1", 3), None);
    assert_eq!(resolve_actor(&path, "main/c1", 0), None);
    assert_eq!(
        resolve_actor(&path, "main/c0", 3).map(|l| l.subject),
        Some("d.rs".into())
    );
    Ok(())
}

#[test]
fn a_torn_or_foreign_line_makes_the_ledger_partial() -> Result<(), String> {
    let dir = writfold_runtime::testdir::Dir::new("ledger").map_err(|e| e.to_string())?;
    let path = dir.join("s.jsonl");
    assert_eq!(read(&path).state, State::Whole);
    append(&path, &cut("s", 0, "compact", "hook"))?;
    assert_eq!(read(&path).state, State::Whole);
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    f.write_all(b"{\"schema\":").map_err(|e| e.to_string())?;
    let torn = read(&path);
    assert!(matches!(torn.state, State::Partial(_)));
    assert_eq!(torn.lines.len(), 1);
    Ok(())
}
