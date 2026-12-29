mod fixture;
mod order;
use super::read;
use fixture::*;
use serde_json::json;
use std::fs;

#[test]
fn read_ranks_static_and_explicit_bodies_not_other_templates() -> Result {
    fixture("ranks", |root| {
        let [a, b] = pair(root);
        assert_eq!((a.round, b.round), (2, 3));
        assert_eq!(a.splice.as_deref(), Some(PRIOR));
        assert_eq!(b.splice.as_deref(), Some(CURRENT));
        assert_eq!(a.body, "attempt");
        assert_eq!(a.until.len(), 1);
        assert_eq!(a.until[0]["witness"]["receipt"], "a");
        assert_eq!(b.until[0]["witness"]["receipt"], "b");
        let names: Vec<_> = a.closure.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["attempt", "leaf", "prep"]);
        assert_eq!(a.closure[0], b.closure[0]);
        assert_ne!(a.closure[1], b.closure[1]);
        assert_eq!(a.closure[2], b.closure[2]);
        let [initial, second] = read(root, &query(2));
        assert_eq!(initial.splice.as_deref(), Some(FIRST));
        assert!(initial.until.is_empty());
        assert_eq!(initial.reason, Some("round-initial"));
        assert_eq!(initial.closure, a.closure);
        assert_eq!(second.reason, None);
        let [last, missing] = read(root, &query(4));
        assert_eq!(last.splice, b.splice);
        assert_eq!(last.reason, None);
        assert_eq!(missing.reason, Some("round-missing"));
        assert!(missing.splice.is_none());
        Ok(())
    })
}

#[test]
fn until_keeps_all_matches_without_borrowing_from_other_splices() -> Result {
    fixture("matches", |root| {
        let mut event = get(root, CURRENT)?;
        let item = event["until"][1].clone();
        event["until"] = json!([item, item]);
        put(root, CURRENT, event.clone())?;
        assert_eq!(pair(root)[1].until, [item.clone(), item]);
        event["until"] = json!([{"gate":"guard", "standing":"failed"}]);
        put(root, CURRENT, event)?;
        let [a, b] = pair(root);
        assert_eq!(a.until.len(), 1);
        assert!(b.until.is_empty());
        assert_eq!(b.splice.as_deref(), Some(CURRENT));
        Ok(())
    })
}

#[test]
fn slots_never_bridge_holes_or_resolve_collisions_by_name() -> Result {
    fixture("slots", |root| {
        let mut other = get(root, DETOUR)?;
        fs::remove_file(root.join(DETOUR))?;
        fs::remove_file(root.join(done_path(DETOUR_STEP)))?;
        invalid(root);
        let [prior, gap] = pair(root);
        assert_eq!(prior.splice.as_deref(), Some(PRIOR));
        assert!(gap.splice.is_none());
        put(root, DETOUR, other.clone())?;
        done(root, DETOUR_STEP)?;
        other["again"] = json!(true);
        for ordinal in [1, 2, 4, 6] {
            let path = DETOUR.replace(".3.", &format!(".{ordinal}."));
            other["ordinal"] = json!(ordinal);
            put(root, &path, other.clone())?;
            invalid(root);
            if ordinal == 4 {
                assert!(pair(root)[1].splice.is_none());
            }
            fs::remove_file(root.join(path))?;
        }
        Ok(())
    })
}

#[test]
fn snapshots_must_be_exact_acyclic_and_pinned_to_the_first_body() -> Result {
    fixture("closure", |root| {
        let event = get(root, CURRENT)?;
        let mut edited = event.clone();
        let prep = &event["includes"][0];
        let leaf = &event["includes"][1];
        let unused = snapshot(root, "unused", "extra:")?;
        let cycle = snapshot(root, "leaf", "back: use=prep")?;
        for includes in [
            json!([prep]),
            json!([prep, leaf, prep]),
            json!([prep, leaf, unused]),
            json!([prep, cycle]),
        ] {
            edited["includes"] = includes;
            put(root, CURRENT, edited.clone())?;
            invalid(root);
        }
        let mut changed = event.clone();
        changed["template"] = snapshot(root, "attempt", "different: use=prep")?;
        put(root, CURRENT, changed)?;
        invalid(root);
        put(root, CURRENT, event.clone())?;
        fs::remove_file(file(root, leaf["digest"].as_str().ok_or("digest")?))?;
        invalid(root);
        assert_eq!(pair(root)[1].splice.as_deref(), Some(CURRENT));
        Ok(())
    })
}

#[test]
fn read_requires_the_exact_loop_gate_intent_and_bound() -> Result {
    fixture("loop", |root| {
        let mut q = query(3);
        q.gate = "other".into();
        assert!(
            read(root, &q)
                .iter()
                .all(|b| b.reason == Some("gate-invalid"))
        );
        q = query(3);
        q.parent = "converge".into();
        assert!(
            read(root, &q)
                .iter()
                .all(|b| b.reason == Some("loop-invalid"))
        );
        let event = get(root, PRIOR)?;
        let mut unintended = event.clone();
        unintended.as_object_mut().ok_or("object")?.remove("again");
        put(root, PRIOR, unintended)?;
        invalid(root);
        put(root, PRIOR, event.clone())?;
        close_attempt(root, 4, "changed")?;
        let mut extra = event;
        extra["ordinal"] = json!(5);
        put(root, &PRIOR.replace(".2.", ".5."), extra)?;
        assert!(
            pair(root)
                .iter()
                .all(|b| b.reason == Some("loop-over-bound"))
        );
        Ok(())
    })
}

#[test]
fn event_keys_are_unique_even_inside_witnesses_and_on_unrelated_splices() -> Result {
    fixture("duplicates", |root| {
        for (path, key, duplicate) in [
            (CURRENT, "receipt", r"rec\u0065ipt"),
            (DETOUR, "run", "run"),
        ] {
            let original = fs::read_to_string(root.join(path))?;
            let edited = original.replace(
                &format!("\"{key}\":"),
                &format!("\"{duplicate}\":0,\"{key}\":"),
            );
            fs::write(root.join(path), edited)?;
            invalid(root);
            fs::write(root.join(path), original)?;
        }
        fs::write(root.join("runs/r/plan/broken.json"), "{")?;
        invalid(root);
        Ok(())
    })
}

#[test]
fn closes_require_agreement_order_and_the_recorded_lock_list() -> Result {
    fixture("closes", |root| {
        let node = "fix#1/converge/attempt#1/try/prep#1/inspect/leaf#1/start";
        let encoded = crate::plan::event::encode(node);
        let skip = format!("runs/r/plan/skip-{encoded}.json");
        assert_eq!(pair(root)[0].reason, None);
        put(
            root,
            &skip,
            json!({"event":"skip", "node":node, "reason":"later", "by":"owner", "author":{"kind":"operator","witness":"typed"}}),
        )?;
        assert_eq!(pair(root)[0].reason, Some("conflicting-closes"));
        fs::remove_file(root.join(done_path(node)))?;
        assert_eq!(pair(root)[0].reason, None);
        let mut pin = json!({"kind":"set", "seq":1, "covers":[], "gates":[],
            "required":{"digest":"absent", "source":"required", "unskippable":["fix"]}});
        put(root, POLICY, pin.clone())?;
        invalid(root);
        pin["required"]["unskippable"] = json!([]);
        put(root, POLICY, pin.clone())?;
        assert_eq!(pair(root)[0].reason, None);
        let duplicate = POLICY.replace("-a.", "-b.");
        put(root, &duplicate, pin)?;
        invalid(root);
        fs::remove_file(root.join(duplicate))?;
        fs::write(root.join(POLICY), "{}")?;
        invalid(root);
        fs::remove_file(root.join(POLICY))?;
        done(root, PARENT)?;
        assert_eq!(pair(root)[0].reason, Some("plan-disorder"));
        Ok(())
    })
}

#[test]
fn nested_loop_rejects_an_over_bound_ancestor_not_an_unrelated_loop() -> Result {
    fixture("ancestor", |root| {
        close_attempt(root, 4, "changed")?;
        done(root, PARENT)?;
        let outer = snapshot(root, "wrap", "top: guard loop=inner max=1")?;
        let inner = snapshot(root, "inner", "converge: fixed loop=task max=2")?;
        let task = snapshot(root, "task", "work:")?;
        let mut top = splice("", 2, &outer);
        top["includes"] = json!([inner, task]);
        put(root, "runs/r/plan/splice-wrap.2.json", top)?;
        let mut q = query(2);
        q.parent = "wrap#2/top/inner#1/converge".into();
        let mut repeat = splice(&q.parent, 2, &task);
        repeat["again"] = json!(true);
        put(
            root,
            "runs/r/plan/splice-wrap.2~top~inner.1~converge~task.2.json",
            repeat,
        )?;
        assert_eq!(read(root, &q)[1].reason, Some("plan-disorder"));
        assert_eq!(pair(root)[1].reason, Some("plan-disorder"));
        done(root, &format!("{}/task#1/work", q.parent))?;
        assert_eq!(read(root, &q)[1].reason, None);
        done(root, &format!("{}/task#2/work", q.parent))?;
        let mut extra = splice("wrap#2/top", 2, &inner);
        extra["again"] = json!(true);
        extra["includes"] = json!([task]);
        put(root, "runs/r/plan/splice-wrap.2~top~inner.2.json", extra)?;
        assert_eq!(read(root, &q)[1].reason, Some("plan-disorder"));
        done(root, &q.parent)?;
        assert_eq!(read(root, &q)[1].reason, Some("loop-over-bound"));
        assert_eq!(pair(root)[1].reason, None);
        Ok(())
    })
}
