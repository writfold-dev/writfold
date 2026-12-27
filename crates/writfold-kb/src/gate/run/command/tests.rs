use super::*;
use crate::workspace::Repo;
use writfold_runtime::testdir::Dir;

fn world(name: &str) -> std::io::Result<(Dir, Workspace)> {
    let dir = Dir::new(&format!("begun-{name}"))?;
    let root = dir.path().to_path_buf();
    std::fs::create_dir_all(root.join(".git"))?;
    let ws = Workspace {
        root: root.clone(),
        repo: Some(Repo {
            work_tree: root.clone(),
            git_dir: root.join(".git"),
            prefix: String::new(),
        }),
        seat: crate::workspace::seat::Seat::default(),
        hook: false,
        look: Default::default(),
        made: Default::default(),
        secret_bypass: crate::workspace::SecretBypass::None,
    };
    Ok((dir, ws))
}

fn begun<'a>(ws: &'a Workspace, stem: &str) -> Begun<'a> {
    let path = format!("runs/r1/gates/{stem}.json");
    attempts::open(ws, "r1", ("unit", "svc"), (stem, &path, None)).unwrap_or_default();
    Begun {
        ws,
        run: "r1".to_owned(),
        stem: stem.to_owned(),
        path,
        closed: false,
    }
}

#[test]
fn an_attempt_left_by_an_error_is_closed_as_failed_when_no_receipt_was_filed() -> std::io::Result<()>
{
    let (_dir, ws) = world("failed")?;
    drop(begun(&ws, "unit-1"));
    let led = attempts::read(&ws, "r1");
    assert_eq!((led.open(), led.claimed().len()), (0, 0));
    assert!(matches!(led.attempts[0].state, attempts::State::Abandoned));
    Ok(())
}

#[test]
fn an_attempt_left_by_an_error_after_the_receipt_is_closed_as_that_filing() -> std::io::Result<()> {
    let (_dir, ws) = world("filed")?;
    let at = ws.root.join("runs/r1/gates/unit-2.json");
    std::fs::create_dir_all(at.parent().unwrap_or(&ws.root)).unwrap_or_default();
    std::fs::write(&at, "{}").unwrap_or_default();
    drop(begun(&ws, "unit-2"));
    let led = attempts::read(&ws, "r1");
    assert_eq!(led.claimed(), vec!["runs/r1/gates/unit-2.json"]);
    Ok(())
}

#[test]
fn a_closed_attempt_is_not_closed_twice() -> std::io::Result<()> {
    let (_dir, ws) = world("once")?;
    begun(&ws, "unit-3").close();
    let led = attempts::read(&ws, "r1");
    assert_eq!(led.attempts.len(), 1);
    assert_eq!(led.cut(), 0);
    Ok(())
}
