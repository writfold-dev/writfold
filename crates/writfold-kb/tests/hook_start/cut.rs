//! The session-start packet's cut follows the drop order.
use writfold_kb::hook::{CONTEXT_LIMIT, DROP_ORDER, Part, fit};

#[test]
fn the_cut_follows_the_drop_order() {
    let block = |c: char, n: usize| format!("{}\n", c.to_string().repeat(n - 1));
    let parts = vec![
        (Part::Behind, block('b', 3000)),
        (Part::Brief, block('r', 3000)),
        (Part::Stale, block('s', 100)),
        (Part::Run, block('u', 3000)),
        (Part::Plan, block('p', 3000)),
        (Part::Inbox, block('i', 2900)),
    ];
    assert_eq!(
        DROP_ORDER,
        [
            Part::Named,
            Part::Brief,
            Part::Run,
            Part::Inbox,
            Part::Stale,
            Part::Behind,
            Part::Flow,
            Part::Plan
        ]
    );
    // 15,000 characters into 9,000 (8,760 once the note's room is kept):
    // the plan position, the behind line and the stale line stay whole,
    // the inbox is cut at a line, the run and the brief are left out, and
    // a last line says so.
    let fitted = fit(&parts, CONTEXT_LIMIT);
    assert!(fitted.chars().count() <= CONTEXT_LIMIT);
    for whole in [&parts[0].1, &parts[2].1, &parts[4].1] {
        assert!(fitted.contains(whole.as_str()));
    }
    let gone = ["uuuu", "rrrr", parts[5].1.as_str()];
    assert!(gone.iter().all(|g| !fitted.contains(g)), "{fitted}");
    assert!(fitted.contains("[… cut to fit the session-start limit"));
    assert!(fitted.ends_with(
        "[session start cut to 9000 characters: cut at a line: inbox; left out: run, brief; the plan position is whole]\n"
    ));
    // The stale line is left out before the behind line.
    let two = fit(&parts[..3], 3290);
    assert!(
        two.starts_with(&parts[0].1) && !two.contains("ssss"),
        "{two}"
    );
    // A required part that cannot be kept is said.
    let plan_only = [
        (Part::Plan, block('p', 3000)),
        (Part::Behind, block('b', 100)),
    ];
    assert!(
        fit(&plan_only, 1000)
            .ends_with("the plan position was cut; run writfold kb plan status]\n")
    );
    // With room left over, the brief is cut at a line with the marker.
    let mut small = parts.clone();
    for (i, size) in [(0, 100), (2, 100), (3, 1000), (4, 100), (5, 100)] {
        small[i].1 = block(['b', 'r', 's', 'u', 'p', 'i'][i], size);
    }
    small[1].1 = "row\n".repeat(3000);
    let fitted = fit(&small, CONTEXT_LIMIT);
    assert!(fitted.chars().count() <= CONTEXT_LIMIT);
    assert!(fitted.starts_with(&small[0].1));
    assert!(fitted.contains("row\n[… cut to fit the session-start limit"));
    for whole in [&small[2].1, &small[3].1, &small[4].1, &small[5].1] {
        assert!(fitted.contains(whole.as_str()));
    }
    assert!(
        fitted.ends_with("cut at a line: brief; the plan position is whole]\n"),
        "{fitted}"
    );
    // Everything fits: unchanged and in display order.
    let few: Vec<(Part, String)> = parts
        .iter()
        .map(|(p, _)| (*p, format!("{p:?}\n")))
        .collect();
    assert_eq!(
        fit(&few, CONTEXT_LIMIT),
        "Behind\nBrief\nStale\nRun\nPlan\nInbox\n"
    );
}
