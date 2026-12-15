use super::{DIR, Test};
use crate::gate::receipt::sha;
use crate::plan::event::{self, Event, Splice};
use crate::plan::fold::{self, Graph};
use crate::plan::pin::{self, Pin, RequiredPin};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const NOW: &str = "2026-12-15T09:00:00Z";

pub fn scratch(tag: &str, test: impl FnOnce(&Path) -> Test) -> Test {
    let root = std::env::temp_dir().join(format!("inventory-{tag}-{}", std::process::id()));
    fs::create_dir(&root)?;
    fs::create_dir_all(root.join(DIR).join(pin::DIR))?;
    let result = test(&root);
    fs::remove_dir_all(root)?;
    result
}

pub fn write(root: &Path, p: &Pin) -> Test<PathBuf> {
    let bytes = pin::bytes("r", p);
    let path = root.join(pin::path(DIR, p.seq, &bytes));
    fs::write(&path, bytes)?;
    Ok(path)
}

pub fn set() -> Pin {
    Pin {
        path: String::new(),
        seq: 1,
        kind: "set".into(),
        covers: vec!["splice-work.1.json".into(), "splice-release.2.json".into()],
        gates: vec![
            ("unit".into(), sha(b"unit")),
            ("deliver:pr-comment".into(), "builtin:pr-comment".into()),
            ("posted:pr-comment".into(), "posted:pr-comment".into()),
        ],
        required: Some(RequiredPin {
            source: ".writfold/plans/required.toml".into(),
            digest: sha(b"required"),
            unskippable: vec!["release".into()],
        }),
        steps: Vec::new(),
        by: None,
        reason: None,
        recorded: NOW.into(),
    }
}

pub fn repin(seq: u64) -> Pin {
    Pin {
        seq,
        kind: "repin".into(),
        covers: vec![],
        by: Some("reviewer".into()),
        reason: Some("remove locks".into()),
        required: Some(RequiredPin {
            source: ".writfold/plans/required.toml".into(),
            digest: "absent".into(),
            unskippable: vec![],
        }),
        ..set()
    }
}

pub fn added() -> Pin {
    Pin {
        seq: 3,
        kind: "use".into(),
        covers: vec!["splice-notes.3.json".into()],
        gates: vec![("review".into(), sha(b"review"))],
        required: None,
        ..set()
    }
}

pub fn graph(count: usize) -> Test<Graph> {
    let mut events = Vec::new();
    let mut snapshots = BTreeMap::new();
    let roots = [
        ("work", "build: unit"),
        ("release", "post: deliver:pr-comment posted:pr-comment"),
        ("notes", "report: review unit"),
    ];
    for (ordinal, (name, step)) in (1..).zip(roots).take(count) {
        let body =
            format!("schema = \"writfold-plan/1\"\nname = \"{name}\"\nsteps = [\"{step}\"]\n");
        let digest = sha(body.as_bytes());
        snapshots.insert(digest.clone(), body.into_bytes());
        let event = Event::Splice(Splice {
            parent: String::new(),
            template: name.into(),
            digest,
            ordinal,
            again: false,
            source: name.into(),
            includes: vec![],
            until: vec![],
            records: Default::default(),
            recorded: NOW.into(),
        });
        events.push((
            event::name(&event),
            String::from_utf8(event::bytes("r", &event))?,
        ));
    }
    let graph = fold::fold("r", "runs/r/plan", events, &|key| {
        snapshots.get(key).cloned()
    });
    assert_eq!(graph.steps.len(), count, "{:?}", graph.invalid);
    Ok(graph)
}
