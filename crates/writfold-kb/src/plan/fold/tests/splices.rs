use super::*;

#[test]
fn interrupted_splice_can_finish_under_the_reordered_parent() -> Result {
    fixture("retry", |root, _| {
        let file = "splice-change.1~check~side.1.json";
        policy(
            root,
            json!({"seq":2,"kind":"use","covers":[file],"gates":[]}),
        )?;
        let pending = graph(root);
        pending.resolved()?;
        assert!(!pending.pinned);
        assert_eq!(pending.steps[1].path, CHECK);
        let t = snapshot(root, "side", &["first:"])?;
        write(
            root,
            file,
            json!({"event":"splice","parent":CHECK,"ordinal":1,"template":t}),
            pending.tip.as_deref(),
            4,
        )?;
        let g = graph(root);
        g.resolved()?;
        assert!(g.pinned);
        assert_eq!(g.steps[1].path, "change#1/check/side#1/first");
        assert_eq!(g.steps[1].begin.entries, 4);
        assert_eq!(g.steps[2].path, CHECK);
        assert_eq!(g.steps[2].usage, 0);
        assert_eq!(g.steps[3].path, BUILD);
        Ok(())
    })
}

#[test]
fn later_splice_requires_its_predecessors_but_can_start_with_a_nested_child() -> Result {
    fixture("reached", |root, _| {
        let tip = graph(root).tip;
        let side = snapshot(root, "side", &["first: use=leaf"])?;
        let leaf = snapshot(root, "leaf", &["child:"])?;
        let extra = snapshot(root, "extra", &["inner:"])?;
        let mut parent = BUILD.to_owned();
        for (seq, t, includes) in [(2, side, vec![leaf]), (3, extra, Vec::new())] {
            let name = t["name"].as_str().ok_or("template")?;
            let file = format!("splice-{}~{name}.1.json", event::encode(&parent));
            policy(
                root,
                json!({"seq":seq,"kind":"use","covers":[file],"gates":[]}),
            )?;
            let mut splice = json!({"event":"splice","ordinal":1,"parent":parent,"template":t});
            if !includes.is_empty() {
                splice["includes"] = json!(includes);
            }
            write(root, &file, splice, tip.as_deref(), seq)?;
            parent = format!("{BUILD}/side#1/first/leaf#1/child");
        }
        // Both splices are below build. Check must have closed first.
        blocked(root);
        done(root, CHECK, tip.as_deref())?;
        let g = graph(root);
        g.resolved()?;
        assert_eq!(g.current(), Some(2));
        assert_eq!(g.steps[2].path, format!("{parent}/extra#1/inner"));
        Ok(())
    })
}
