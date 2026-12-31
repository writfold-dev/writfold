use super::{
    AgentId, CallId, Command, Event, Kind, Released, Site, pass, released, waits, want, words,
};

/// AgentLoop's WordsKept and NoFalseSettle: beside a running command the
/// driver applies the sibling's answer but holds its stop consultation.
#[test]
fn a_stop_keeps_unjudged_words_beside_a_siblings_command_on_replay_too() {
    use super::super::gate_reach::{Live, said};
    use crate::{engine::report::How, event::Setup, tool::Status, turn::Phase};

    let mut live = Live::new(Setup {
        standings: Default::default(),
        own_trees: false,
        former_addresses: false,
        no_operator: false,
        requests: None,
        compact: None,
    });
    let (main, slow, quick) = (AgentId::MAIN, AgentId(1), AgentId(2));
    let prompt = |text: &str| Event::Prompt {
        agent: main,
        text: text.into(),
        blocks: Vec::new(),
    };
    let opened = live.feed(prompt("go"));
    live.pass_all(&opened);
    let spawns = live.feed(Event::ModelCalls {
        agent: main,
        calls: vec![
            want("spawn", Kind::Spawn, "slow"),
            want("spawn", Kind::Spawn, "quick"),
        ],
    });
    for (agent, site, wait, call) in waits(&spawns) {
        let child = live.feed(pass(agent, site, wait, call));
        live.pass_all(&child);
    }
    live.feed(Event::ModelText {
        agent: slow,
        text: "still working".into(),
    });
    let command = live.feed(super::super::children::wants(
        slow,
        "run",
        Kind::Shell,
        "make",
    ));
    live.pass_all(&command);
    assert_eq!(live.engine.phase(slow), Some(Phase::Running(CallId(3))));
    live.feed(Event::ModelText {
        agent: quick,
        text: "found it".into(),
    });
    let done = live.feed(Event::ModelDone { agent: quick });
    assert_eq!(waits(&done)[0].1, Site::Stop);
    let stopped = live.feed(Event::Interrupt { agent: main });
    assert!(stopped.iter().any(|command| matches!(command,
        Command::Release(row) if row.call == CallId(2) && row.how == How::Cut
    )));
    live.feed(Event::ToolReturned {
        call: CallId(3),
        outcome: super::super::batch::ok("built"),
    });
    live.pass_all(&done);
    let again = live.feed(prompt("go on"));
    let (agent, site, wait, call) = waits(&again)[0];
    let next = live.feed(pass(agent, site, wait, call));
    let rows = released(&next).cloned().unwrap_or_default();
    assert!(
        rows.iter().any(|row| matches!(row,
            Released::Result { call: CallId(2), outcome }
                if outcome.status == Status::Error && outcome.receipt.record.is_none()
                    && outcome.receipt.source.is_none() && outcome.text.starts_with("stopped: ")
                    && outcome.text.contains("unsettled") && outcome.text.contains("found it")
        )),
        "{rows:?}"
    );
    assert!(!rows.iter().any(|row| words(row).contains("still working")));
    assert!(
        rows.iter()
            .any(|row| words(row).contains("main/quick stopped"))
    );
    assert_eq!(live.engine.report_note(quick), None);
    let (_, commands) = crate::replay::replay(live.seen);
    assert_eq!(said(&commands), live.all);
}
