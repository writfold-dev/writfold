mod fixture;

use super::{Inventory, digest, read, sha};
use crate::plan::pin;
use fixture::{added, graph, repin, scratch, set, write};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

const DIR: &str = "runs/r";
type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn load(root: &Path) -> Result<Inventory, String> {
    read(root, DIR, "r")
}

#[test]
fn parent_binds_sorted_raw_pairs_run_and_tip() {
    let inv = Inventory::default();
    let mut events = [
        ("z.json".into(), "z\n".into()),
        ("a.json".into(), "a".into()),
    ];
    let parent = inv.parent("r", None, &events, 0);
    assert_eq!(
        parent.as_deref(),
        Some("sha256:92ca70e6b8f61884eb25aac55f99212d73e7fe9462744ffcb9abdb91981f8c74")
    );
    events.reverse();
    assert_eq!(parent, inv.parent("r", None, &events, 0));
    assert_ne!(parent, inv.parent("x", None, &events, 0));
    assert_ne!(parent, inv.parent("r", parent.as_deref(), &events, 0));
    assert_eq!(None, inv.parent("r", None, &events, 1));
    events[1].1.pop();
    assert_ne!(parent, inv.parent("r", None, &events, 0));
    events[1].0 = "a.json".into();
    assert_eq!(None, inv.parent("r", None, &events, 0));
}

#[test]
fn parent_takes_the_sequence_prefix_before_sorting_by_name() -> Test {
    scratch("hashes", |root| {
        let first = write(root, &set())?;
        let parent = load(root)?.parent("r", None, &[], 1);
        for seq in (2..=11).rev() {
            write(root, &repin(seq))?;
        }
        let inv = load(root)?;
        let mut pairs = Vec::new();
        for (seq, pin) in (1..).zip(&inv.pins) {
            assert_eq!(pin.seq, seq);
            let (_, name) = pin.path.rsplit_once('/').ok_or("path")?;
            pairs.push((name, digest(&fs::read(root.join(&pin.path))?)));
        }
        pairs.pop();
        pairs.sort();
        let encoded = serde_json::to_string(&pairs)?;
        let body = format!(r#"["writfold:plan-parent:1","r",null,[],{encoded}]"#);
        assert_eq!(inv.parent("r", None, &[], 10), Some(sha(body.as_bytes())));
        fs::write(first, "changed after reading")?;
        assert_eq!(inv.parent("r", None, &[], 1), parent);
        assert!(load(root).is_err());
        Ok(())
    })
}

#[test]
fn each_splice_and_repin_covers_exactly_its_own_cut() -> Test {
    scratch("prefix", |root| {
        write(root, &set())?;
        write(root, &repin(2))?;
        write(root, &added())?;
        let mut inv = load(root)?;
        let (start, end) = (graph(2)?, graph(3)?);
        assert!(inv.pinned(&start, 1) && inv.pinned(&start, 2));
        assert!(!inv.pinned(&start, 0) && !inv.pinned(&start, 3));
        assert!(!inv.pinned(&end, 2) && inv.pinned(&end, 3) && !inv.pinned(&end, 4));
        assert!(!inv.pending(&end));
        // A later repin cannot supply a missing original word, even posted:.
        for i in 0..3 {
            let word = inv.pins[0].gates.remove(i);
            assert!(!inv.pinned(&end, 3));
            inv.pins[0].gates.insert(i, word);
        }
        inv.pins[1].gates.pop();
        assert!(inv.pinned(&start, 1));
        assert!(!inv.pinned(&start, 2));
        Ok(())
    })
}

#[test]
fn repin_overrides_name_the_definition_in_that_steps_done_record() -> Test {
    use crate::plan::event::{Done, Met};
    scratch("overrides", |root| {
        let mut current = graph(2)?;
        let step = current.steps.first_mut().ok_or("work")?;
        let mut change = repin(2);
        change.gates[0].1 = sha(b"new unit");
        change
            .steps
            .push((step.path.clone(), "unit".into(), sha(b"unit")));
        write(root, &set())?;
        write(root, &change)?;
        let inv = load(root)?;
        assert!(!inv.pinned(&current, 2));
        let done = Done {
            node: current.steps[0].path.clone(),
            gates: Vec::new(),
            met: vec![Met {
                gate: "unit".into(),
                standing: "satisfied".into(),
                evidence: None,
                definition: sha(b"unit"),
                content: sha(b"content"),
            }],
            premises: vec![],
            records: Default::default(),
            recorded: change.recorded,
        };
        current.steps[0].done = Some(("done-work.1~build.json".into(), done));
        assert!(inv.pinned(&current, 2));
        current.steps[0].done.as_mut().ok_or("done")?.1.met[0].definition = sha(b"other");
        assert!(!inv.pinned(&current, 2));
        Ok(())
    })
}

#[test]
fn only_one_unmatched_last_pin_can_be_retried_and_only_for_its_splices() -> Test {
    scratch("interrupted", |root| {
        fs::write(root.join("runs/r/policy/.writfold-kb-1-0.tmp"), "partial")?;
        write(root, &set())?;
        let first = load(root)?;
        assert!(first.pending(&graph(0)?));
        assert!(!first.pending(&graph(1)?) && !first.pinned(&graph(1)?, 1));
        write(root, &repin(2))?;
        write(root, &added())?;
        let inv = load(root)?;
        assert!(!inv.pinned(&graph(2)?, 3) && inv.pending(&graph(2)?));
        let mut retry = added();
        retry.seq = 0;
        retry.recorded = crate::time::stamp(0);
        assert!(pin::next(root, &inv.pins, retry.clone(), 3)?.is_none());
        retry.covers = vec!["splice-other.3.json".into()];
        assert!(pin::next(root, &inv.pins, retry, 3).is_err());
        write(root, &repin(4))?;
        let broken = load(root)?;
        assert!(!broken.pending(&graph(2)?) && !broken.pinned(&graph(2)?, 4));
        Ok(())
    })
}

#[test]
fn reject_ambiguous_sequences_aliases_links_and_duplicates() -> Test {
    scratch("files", |root| {
        let dir = root.join("runs/r/policy");
        fs::remove_dir(&dir)?;
        assert!(load(root)?.pins.is_empty());
        symlink("missing", &dir)?;
        assert!(load(root).is_err());
        fs::remove_file(&dir)?;
        fs::create_dir(&dir)?;
        let first = write(root, &set())?;
        let third = write(root, &repin(3))?;
        assert!(load(root).is_err());
        write(root, &repin(2))?;
        assert_eq!(load(root)?.pins.len(), 3);
        let mut other = repin(3);
        other.reason = Some("parallel".into());
        let competing = write(root, &other)?;
        assert!(load(root).is_err());
        fs::remove_file(competing)?;
        let alias = dir.join("pin-01-00000000.json");
        fs::copy(&first, &alias)?;
        assert!(load(root).is_err());
        fs::remove_file(&alias)?;
        let raw = fs::read_to_string(&third)?;
        let target = root.join("target");
        fs::rename(&third, &target)?;
        symlink(&target, &third)?;
        assert!(load(root).is_err());
        fs::remove_file(&third)?;
        fs::write(&third, format!("{raw}\n"))?;
        assert!(load(root).is_err());
        fs::remove_file(third)?;
        let duplicate = raw.replacen("\"gate\":", "\"gate\":\"shadow\",\"gate\":", 1);
        fs::write(
            root.join(pin::path(DIR, 3, duplicate.as_bytes())),
            duplicate,
        )?;
        assert!(load(root).is_err());
        Ok(())
    })
}

#[test]
fn redigested_impossible_writer_fields_do_not_make_valid_pins() -> Test {
    scratch("fields", |root| {
        let mut missing = set();
        missing.required = None;
        let mut malformed = set();
        malformed.gates[2].1 = sha(b"posted");
        let mut repeated = set();
        repeated.gates.push(("unit".into(), sha(b"different")));
        let mut wrong = set();
        wrong.kind = "use".into();
        for bad in [missing, malformed, repeated, wrong] {
            let path = write(root, &bad)?;
            assert!(load(root).is_err());
            fs::remove_file(path)?;
        }
        write(root, &set())?;
        let mut changed = repin(2);
        changed.by = None;
        write(root, &changed)?;
        assert!(load(root).is_err());
        Ok(())
    })
}
