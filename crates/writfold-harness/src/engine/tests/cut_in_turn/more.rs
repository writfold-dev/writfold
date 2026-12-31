//! Second-mark spacing, weighing guard (`CreditSpared`), summary identity
//! (`SummaryIsOwn`), 1-request-left bare cut, interrupt during summary, and
//! messages typed while a mid-turn cut runs (#1588).
use super::{CutModel, CutPolicy, answer, call_read, consult_of, digest_cmd, run_turn, tools_with};
use crate::{
    engine::Engine,
    event::{Command, Cut, Digest, Event, Released, Used, View, Weight},
    id::{AgentId, CallId, Consult, CutId},
    port::ModelStep,
    site::{Site, Verdict},
    tool::{Coverage, Kind, Outcome, Receipt, Status},
    turn::{Ended, Phase},
};

/// Advance an engine with `limit`/`hard` into a mid-turn cut waiting at `Weighed`.
fn reach_mid_turn_weigh(engine: &mut Engine) {
    let open = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "first".into(),
        blocks: Vec::new(),
    });
    let pc = consult_of(&open, Site::PromptSubmit).unwrap_or(Consult(0));
    engine.step(answer(pc, Site::PromptSubmit, Verdict::pass()));
    engine.step(Event::ModelUsage {
        agent: AgentId::MAIN,
        used: Used::of(1_200),
        stated: None,
    });
    let asked = engine.step(Event::ModelCall {
        agent: AgentId::MAIN,
        tool: "read".into(),
        kind: Kind::Read,
        subject: "a".into(),
        args: String::new(),
    });
    let pre_tool = consult_of(&asked, Site::PreTool).unwrap_or(Consult(0));
    engine.step(Event::Verdict {
        agent: AgentId::MAIN,
        site: Site::PreTool,
        consult: pre_tool,
        call: Some(CallId(1)),
        verdict: Verdict::pass(),
    });
    let pt_cmds = engine.step(Event::ToolReturned {
        call: CallId(1),
        outcome: Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: "ok".into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        },
    });
    let pt = consult_of(&pt_cmds, Site::PostTool).unwrap_or(Consult(0));
    let weigh = engine.step(Event::Verdict {
        agent: AgentId::MAIN,
        site: Site::PostTool,
        consult: pt,
        call: Some(CallId(1)),
        verdict: Verdict::pass(),
    });
    assert!(weigh.iter().any(|c| matches!(c, Command::Weigh { .. })));
}

#[test]
fn at_hard_mark_refused_cuts_try_every_request_and_deduplicate_notice() {
    let mut script = Vec::new();
    for _ in 0..4 {
        let mut s = vec![ModelStep::Usage(Used::of(2_000))];
        s.extend(call_read("a.rs"));
        script.push(s);
    }
    script.push(vec![ModelStep::Text("end".into()), ModelStep::Done]);
    let weight = Weight {
        dropped: 3,
        keep: 2,
        dropped_chars: 4_000,
        room_left: Some(200_000),
    };
    let mut model = CutModel::new(script, weight);
    let mut policy = CutPolicy::new(Vec::new());
    policy.refuse_pre = Some("locked".into());
    let mut engine = Engine::new().0.with_compact(1_000, 1_500);
    let views = run_turn(&mut engine, &mut model, &mut policy, &tools_with("ok"), 800);
    assert_eq!(policy.pre_asks, 4, "tried once before each of 4 requests");
    let notices: Vec<&str> = views
        .iter()
        .filter_map(|v| match v {
            View::Notice { text, .. } if text.starts_with("not cut:") => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        notices.len(),
        1,
        "not repeated for same reason: {notices:?}"
    );
}

#[test]
fn at_hard_mark_summaries_stay_spaced_by_eight_requests() {
    let mut script = Vec::new();
    for _ in 0..9 {
        let mut s = vec![ModelStep::Usage(Used::of(2_000))];
        s.extend(call_read("a.rs"));
        script.push(s);
    }
    script.push(vec![ModelStep::Text("end".into()), ModelStep::Done]);
    let weight = Weight {
        dropped: 3,
        keep: 2,
        dropped_chars: 4_000,
        room_left: Some(200_000),
    };
    let mut model = CutModel::new(script, weight);
    let mut policy = CutPolicy::new(Vec::new());
    let mut engine = Engine::new().0.with_compact(1_000, 1_500);
    run_turn(
        &mut engine,
        &mut model,
        &mut policy,
        &tools_with("ok"),
        2_000,
    );
    assert_eq!(model.cuts.len(), 9, "cut before every request at hard");
    assert_eq!(model.digests, 2, "summaries 8 requests apart: #1 and #9");
}

#[test]
fn at_hard_mark_no_room_spares_pre_compact_until_gap_passes() {
    let mut script = Vec::new();
    for _ in 0..4 {
        let mut s = vec![ModelStep::Usage(Used::of(2_000))];
        s.extend(call_read("a.rs"));
        script.push(s);
    }
    script.push(vec![ModelStep::Text("done".into()), ModelStep::Done]);
    let weight = Weight {
        dropped: 1,
        keep: 2,
        dropped_chars: 400,
        room_left: Some(200_000),
    };
    let mut model = CutModel::new(script, weight);
    model.cut_result = Cut::Tiny;
    let mut policy = CutPolicy::new(Vec::new());
    let mut engine = Engine::new().0.with_compact(1_000, 1_500);
    run_turn(&mut engine, &mut model, &mut policy, &tools_with("ok"), 800);
    assert_eq!(policy.pre_asks, 1, "forced tries spared pre-compact");
}

#[test]
fn a_late_summary_after_interrupt_changes_neither_the_next_cut_nor_charge() {
    let mut engine = Engine::new().0.with_compact(1_000, 1_500);
    reach_mid_turn_weigh(&mut engine);
    let weight = Weight {
        dropped: 3,
        keep: 2,
        dropped_chars: 4_000,
        room_left: Some(200_000),
    };
    let pre_cmds = engine.step(Event::Weighed {
        agent: AgentId::MAIN,
        weight: Some(weight),
    });
    let pre = consult_of(&pre_cmds, Site::PreCompact).unwrap_or(Consult(0));
    let dig1 = engine.step(answer(pre, Site::PreCompact, Verdict::pass()));
    let cut1 = digest_cmd(&dig1).unwrap_or(CutId(0));
    assert_ne!(cut1, CutId(0));

    // Interrupt while summary #1 is in flight: turn ends, conversation uncut.
    let intr = engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    assert!(intr.iter().any(|c| matches!(
        c,
        Command::Show(View::TurnEnded {
            agent: AgentId::MAIN,
            how: Ended::Interrupted
        })
    )));
    assert!(!intr.iter().any(|c| matches!(c, Command::Cut { .. })));
    assert_eq!(engine.phase(AgentId::MAIN), Some(Phase::Idle));

    // Second cut at turn end waits on summary #2.
    engine.step(Event::Compact { asked: None });
    let pre2 = engine.step(Event::Weighed {
        agent: AgentId::MAIN,
        weight: Some(weight),
    });
    let pre2_id = consult_of(&pre2, Site::PreCompact).unwrap_or(Consult(0));
    let dig2 = engine.step(answer(pre2_id, Site::PreCompact, Verdict::pass()));
    let cut2 = digest_cmd(&dig2).unwrap_or(CutId(0));
    assert_ne!(cut2, cut1);

    // Late summary #1 changes NOTHING: no PostCompact and no usage charge.
    let stale = engine.step(Event::Digested {
        agent: AgentId::MAIN,
        cut: cut1,
        digest: Digest {
            text: Ok("STALE SUMMARY".into()),
            used: Some(Used::of(999)),
        },
    });
    assert!(stale.is_empty(), "stale summary changed state: {stale:?}");

    // Own summary #2 advances and feeds Cut.
    let fresh = engine.step(Event::Digested {
        agent: AgentId::MAIN,
        cut: cut2,
        digest: Digest {
            text: Ok("OWN SUMMARY".into()),
            used: Some(Used::of(50)),
        },
    });
    let post2 = consult_of(&fresh, Site::PostCompact).unwrap_or(Consult(0));
    let cut_cmds = engine.step(answer(post2, Site::PostCompact, Verdict::pass()));
    assert!(cut_cmds.iter().any(|c| matches!(
        c,
        Command::Cut { summary: Some(s), .. } if s == "OWN SUMMARY"
    )));
}

#[test]
fn one_request_left_cuts_without_a_summary_and_sends_the_request() {
    let mut step1 = vec![ModelStep::Usage(Used::of(1_200))];
    step1.extend(call_read("a.rs"));
    let step2 = vec![ModelStep::Text("last answer".into()), ModelStep::Done];
    let weight = Weight {
        dropped: 3,
        keep: 2,
        dropped_chars: 4_000,
        room_left: Some(200_000),
    };
    let mut model = CutModel::new(vec![step1, step2], weight);
    let mut policy = CutPolicy::new(Vec::new());
    let mut engine = Engine::with_limits(2, 20, 8).0.with_compact(1_000, 1_500);
    let views = run_turn(&mut engine, &mut model, &mut policy, &tools_with("ok"), 400);
    assert_eq!(model.digests, 0, "no summary when only 1 request is left");
    assert_eq!(model.cuts, vec![(2, true, None)]);
    assert!(views.iter().any(|v| matches!(
        v,
        View::TurnEnded {
            agent: AgentId::MAIN,
            how: Ended::Settled
        }
    )));
}

#[test]
fn a_message_typed_during_a_mid_turn_cut_goes_in_the_request_after_it() {
    let mut engine = Engine::new().0.with_compact(1_000, 1_500);
    reach_mid_turn_weigh(&mut engine);
    let pre_cmds = engine.step(Event::Weighed {
        agent: AgentId::MAIN,
        weight: Some(Weight {
            dropped: 3,
            keep: 2,
            dropped_chars: 4_000,
            room_left: Some(200_000),
        }),
    });
    engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "also check tests".into(),
        blocks: Vec::new(),
    });
    let pre = consult_of(&pre_cmds, Site::PreCompact).unwrap_or(Consult(0));
    let dig = engine.step(answer(pre, Site::PreCompact, Verdict::pass()));
    let cut_id = digest_cmd(&dig).unwrap_or(CutId(0));
    let post = engine.step(Event::Digested {
        agent: AgentId::MAIN,
        cut: cut_id,
        digest: Digest {
            text: Ok("sum".into()),
            used: Some(Used::of(20)),
        },
    });
    let post_id = consult_of(&post, Site::PostCompact).unwrap_or(Consult(0));
    engine.step(answer(post_id, Site::PostCompact, Verdict::pass()));
    let after_cut = engine.step(Event::Cut {
        agent: AgentId::MAIN,
        cut: Cut::Done {
            dropped: 3,
            kept: 2,
            prompts: 1,
        },
    });
    let typed_ps = consult_of(&after_cut, Site::PromptSubmit).unwrap_or(Consult(0));
    assert_ne!(typed_ps, Consult(0));
    let sent = engine.step(answer(typed_ps, Site::PromptSubmit, Verdict::pass()));
    assert!(
        sent.iter().any(|c| matches!(
            c,
            Command::Request { released, .. }
                if released.iter().any(|r| matches!(r, Released::Prompt { text, .. } if text == "also check tests"))
        )),
        "{sent:?}"
    );
}
