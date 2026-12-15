use super::fixture::*;
use super::read;
use serde_json::json;
use std::fs;

#[test]
fn repeats_without_any_prerequisite_closes_keep_locators_but_not_order() -> Result {
    fixture("no-closes", |root| {
        for entry in fs::read_dir(root.join("runs/r/plan"))? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with("done-") {
                fs::remove_file(entry.path())?;
            }
        }
        let [prior, current] = pair(root);
        assert_eq!(prior.splice.as_deref(), Some(PRIOR));
        assert_eq!(current.splice.as_deref(), Some(CURRENT));
        assert_eq!(prior.reason, Some("plan-disorder"));
        assert_eq!(current.reason, Some("plan-disorder"));
        Ok(())
    })
}

#[test]
fn open_intervening_splice_prevents_the_next_body_start() -> Result {
    fixture("open-detour", |root| {
        fs::remove_file(root.join(done_path(DETOUR_STEP)))?;
        assert!(pair(root).iter().all(|b| b.reason == Some("plan-disorder")));
        fs::remove_file(root.join(CURRENT))?;
        assert_eq!(pair(root)[0].reason, None);
        Ok(())
    })
}

#[test]
fn newest_body_can_begin_with_an_open_spliced_child() -> Result {
    fixture("open-child", |root| {
        close_attempt(root, 4, "changed")?;
        done(root, PARENT)?;
        let outer = snapshot(root, "wrap", "top: guard loop=task max=2")?;
        let task = snapshot(root, "task", "work:")?;
        let mut top = splice("", 2, &outer);
        top["includes"] = json!([task]);
        put(root, "runs/r/plan/splice-wrap.2.json", top)?;
        done(root, "wrap#2/top/task#1/work")?;
        let mut repeat = splice("wrap#2/top", 2, &task);
        repeat["again"] = json!(true);
        put(root, "runs/r/plan/splice-wrap.2~top~task.2.json", repeat)?;
        let child = snapshot(root, "extra", "check:")?;
        put(
            root,
            "runs/r/plan/splice-wrap.2~top~task.2~work~extra.1.json",
            splice("wrap#2/top/task#2/work", 1, &child),
        )?;
        let mut q = query(2);
        q.parent = "wrap#2/top".into();
        q.gate = "guard".into();
        assert_eq!(read(root, &q)[1].reason, None);
        Ok(())
    })
}
