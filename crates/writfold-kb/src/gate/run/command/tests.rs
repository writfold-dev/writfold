use super::*;
use crate::workspace::Repo;

fn world(name: &str) -> Workspace {
    let root = std::env::temp_dir().join(format!("wf-begun-{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join(".git")).unwrap_or_default();
    Workspace {
        root: root.clone(),
        repo: Some(Repo {
            work_tree: root.clone(),
            git_dir: root.join(".git"),
            prefix: String::new(),
        }),
        seat: crate::seat::Seat::default(),
    }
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
fn an_attempt_left_by_an_error_is_closed_as_failed_when_no_receipt_was_filed() {
    let ws = world("failed");
    drop(begun(&ws, "unit-1"));
    let led = attempts::read(&ws, "r1");
    assert_eq!((led.open(), led.claimed().len()), (0, 0));
    assert!(matches!(led.attempts[0].state, attempts::State::Abandoned));
}

#[test]
fn an_attempt_left_by_an_error_after_the_receipt_is_closed_as_that_filing() {
    let ws = world("filed");
    let at = ws.root.join("runs/r1/gates/unit-2.json");
    std::fs::create_dir_all(at.parent().unwrap_or(&ws.root)).unwrap_or_default();
    std::fs::write(&at, "{}").unwrap_or_default();
    drop(begun(&ws, "unit-2"));
    let led = attempts::read(&ws, "r1");
    assert_eq!(led.claimed(), vec!["runs/r1/gates/unit-2.json"]);
}

#[test]
fn a_closed_attempt_is_not_closed_twice() {
    let ws = world("once");
    begun(&ws, "unit-3").close();
    let led = attempts::read(&ws, "r1");
    assert_eq!(led.attempts.len(), 1);
    assert_eq!(led.cut(), 0);
}
