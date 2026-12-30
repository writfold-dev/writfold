//! #1841: up to 32 calls in a response run in order; >32 are refused whole
//! with a refusal per call; 12 spawns start 8 children and answer 4 alone
//! with "not started: eight children work; wait for one".
use super::*;

#[test]
fn nine_and_thirty_two_calls_release_in_order_and_thirty_three_are_refused() {
    for count in [9_usize, 32] {
        let mut engine = started();
        let main = AgentId::MAIN;
        let calls = (0..count)
            .map(|n| want("read", Kind::Read, &format!("{n}.rs")))
            .collect();
        let asked = engine.step(Event::ModelCalls { agent: main, calls });
        let judged = waits(&asked);
        assert_eq!(judged.len(), count);
        for (_, site, consult, call) in &judged {
            engine.step(pass(main, *site, *consult, *call));
        }
        // Return in reverse order: results still release in call order.
        let mut last = Vec::new();
        for id in (1..=count as u64).rev() {
            let back = engine.step(Event::ToolReturned {
                call: CallId(id),
                outcome: ok(&format!("r{id}")),
            });
            for (_, site, wait, call) in waits(&back) {
                last = engine.step(pass(main, site, wait, call));
            }
        }
        let rows: Vec<(u64, String)> = released(&last)
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| match row {
                        Released::Result { call, outcome } => Some((call.0, outcome.text.clone())),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let want: Vec<(u64, String)> = (1..=count as u64).map(|n| (n, format!("r{n}"))).collect();
        assert_eq!(rows, want, "count {count}");
    }
    let mut engine = started();
    let calls = (0..33)
        .map(|n| want("read", Kind::Read, &format!("{n}.rs")))
        .collect();
    let out = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls,
    });
    assert!(waits(&out).is_empty());
    let rows = released(&out).map(Vec::as_slice).unwrap_or_default();
    assert_eq!(rows.len(), 33);
    assert!(
        rows.iter()
            .all(|row| matches!(row, Released::Refusal { .. }))
    );
}

#[test]
fn twelve_spawns_start_eight_and_answer_four_not_started() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let calls = (1..=12)
        .map(|n| want("spawn", Kind::Spawn, &format!("w{n}")))
        .collect();
    let asked = engine.step(Event::ModelCalls { agent: main, calls });
    let judged = waits(&asked);
    assert_eq!(judged.len(), 12);
    let mut kids = Vec::new();
    let mut not_started = Vec::new();
    for (_, site, wait, call) in judged {
        let out = engine.step(pass(main, site, wait, call));
        for cmd in &out {
            if let Command::Show(View::AgentAdded { agent, .. }) = cmd {
                kids.push(*agent);
            }
            if let Command::Consult {
                agent,
                site: Site::SubagentReturn,
                consult,
                call: Some(c),
                outcome: Some(o),
                ..
            } = cmd
            {
                assert_eq!(
                    o.text, "not started: eight children work; wait for one",
                    "{o:?}"
                );
                not_started.push((*agent, *consult, c.id));
            }
        }
        for (kid, site, wait, call) in waits(&out) {
            if kid != main {
                engine.step(pass(kid, site, wait, call));
            }
        }
    }
    assert_eq!(kids.len(), 8, "eight children started");
    assert_eq!(not_started.len(), 4, "four surplus spawns refused alone");
    for (agent, consult, id) in not_started {
        let out = engine.step(pass(agent, Site::SubagentReturn, consult, Some(id)));
        assert!(released(&out).is_none());
    }
    let mut last = Vec::new();
    for (i, kid) in kids.into_iter().enumerate() {
        engine.step(Event::ModelText {
            agent: kid,
            text: format!("done {}", i + 1),
        });
        let done = engine.step(Event::ModelDone { agent: kid });
        let (who, site, wait, call) = waits(&done)[0];
        let ended = engine.step(pass(who, site, wait, call));
        for (agent, site, wait, call) in waits(&ended) {
            last = engine.step(pass(agent, site, wait, call));
        }
    }
    let rows = released(&last).map(Vec::as_slice).unwrap_or_default();
    let results: Vec<(u64, Status, String)> = rows
        .iter()
        .filter_map(|row| match row {
            Released::Result { call, outcome } => {
                Some((call.0, outcome.status, outcome.text.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 12, "{rows:?}");
    for (idx, (id, status, text)) in results.iter().enumerate() {
        assert_eq!(*id, (idx + 1) as u64);
        if idx < 8 {
            assert_eq!(*status, Status::Ok, "child {}", idx + 1);
        } else {
            assert_eq!(*status, Status::Error, "surplus {}", idx + 1);
            assert_eq!(text, "not started: eight children work; wait for one");
        }
    }
}
