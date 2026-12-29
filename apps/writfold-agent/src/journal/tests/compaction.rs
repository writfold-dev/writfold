//! The lines of a context cut (#457, #854), and of taking messages back (#872).
use super::*;

#[test]
fn every_step_of_a_cut_is_read_back_as_it_was() -> Result<(), String> {
    for event in [
        Event::TakeBack,
        Event::Compact { asked: None },
        Event::Compact {
            asked: Some("keep the \"why\"".into()),
        },
        Event::Weighed {
            agent: AgentId(0),
            weight: Some(writfold_harness::event::Weight {
                dropped: 7,
                keep: 3,
                dropped_chars: 12_000,
                room_left: Some(300_000),
            }),
        },
        Event::Weighed {
            agent: AgentId(0),
            weight: None,
        },
        Event::Digested {
            agent: AgentId(0),
            cut: writfold_harness::id::CutId(2),
            digest: writfold_harness::event::Digest {
                text: Ok("read a\nthen b".into()),
                used: Some(Used::of(9)),
            },
        },
        Event::Digested {
            agent: AgentId(0),
            cut: writfold_harness::id::CutId(3),
            digest: writfold_harness::event::Digest {
                text: Err("interrupted".into()),
                used: None,
            },
        },
        Event::Cut {
            agent: AgentId(0),
            cut: writfold_harness::event::Cut::Done {
                dropped: 5,
                kept: 9,
                prompts: 2,
            },
        },
        Event::Cut {
            agent: AgentId(0),
            cut: writfold_harness::event::Cut::Tiny,
        },
    ] {
        let line = codec::applied(&event).to_string();
        assert_eq!(decode::line(&line)?, Line::Applied(event), "{line}");
    }
    Ok(())
}
