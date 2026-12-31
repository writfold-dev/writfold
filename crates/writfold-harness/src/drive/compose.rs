//! Stepping a live `compose` script from look pause to look pause (#1864).
//!
//! Every look is judged under the agent's own scope, standings, mode, and
//! Core policy, asking the operator when a direct call would ask, and
//! journaled with its digest. Replay never calls this module and starts no
//! guest. Free functions keep `Driver`'s inherent method count within budget.
use super::aside::{self, Aside, Heard};
use super::{Driver, Ports};
use crate::engine::Engine;
use crate::engine::compose::{ComposeDecision, answer_ask, judge_look};
use crate::event::{Closure, Event, View};
use crate::id::{AgentId, CallId, RequestId};
use crate::port::{ComposeLook, LookAnswer, LookScript, LookStep};
use crate::tool::{Allowed, Call, Outcome, ResultClass};
use crate::wants::Wants;

fn is_look_tool(name: &str) -> bool {
    matches!(name, "read" | "search" | "kb")
}

/// Step a live `compose` script to completion, judging each look as a call.
pub(super) fn run_compose(
    driver: &mut Driver,
    parent: &Call,
    mut script: Box<dyn LookScript>,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    (mut aside, shown): (Option<&mut Aside<'_>>, &mut Vec<View>),
) -> (Outcome, ResultClass) {
    let mut answer: Option<LookAnswer> = None;
    let mut look_index: usize = 0;
    loop {
        if compose_interrupted(driver, parent.agent, &mut *script) {
            answer = Some(LookAnswer::Stopped("interrupted by operator".into()));
        }
        match script.next(answer.take()) {
            LookStep::Done { outcome, class } => return (outcome, class),
            LookStep::Look { line, call: named } => {
                look_index = look_index.saturating_add(1);
                emit_progress(
                    driver,
                    parent.id,
                    look_index,
                    engine,
                    ports,
                    (&mut aside, shown),
                );
                let next = handle_look(
                    driver,
                    parent,
                    (look_index, line),
                    named,
                    engine,
                    ports,
                    (&mut aside, shown),
                );
                if matches!(next, LookAnswer::Stopped(_)) {
                    script.stop();
                }
                answer = Some(next);
            }
        }
    }
}

fn compose_interrupted(driver: &Driver, agent: AgentId, script: &mut dyn LookScript) -> bool {
    let hit = driver
        .queue
        .iter()
        .any(|ev| matches!(ev, Event::Interrupt { agent: who } if *who == agent));
    if hit {
        script.stop();
    }
    hit
}

fn emit_progress(
    driver: &mut Driver,
    call: CallId,
    looks: usize,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    (aside, shown): (&mut Option<&mut Aside<'_>>, &mut Vec<View>),
) {
    let word = if looks == 1 { "look" } else { "looks" };
    let ev = Event::ToolOutput {
        call,
        chunk: format!("compose: {looks} {word}"),
    };
    let mut views = Vec::new();
    driver.note(&ev, ports.journal.as_deref_mut(), &mut views);
    for cmd in engine.step(ev) {
        driver.carry_out(cmd, engine, ports, &mut views);
    }
    match aside.as_deref_mut() {
        Some(edge) => (edge.show)(views),
        None => shown.extend(views),
    }
}

fn handle_look(
    driver: &mut Driver,
    parent: &Call,
    (index, line): (usize, u32),
    named: crate::event::Named,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    (aside, shown): (&mut Option<&mut Aside<'_>>, &mut Vec<View>),
) -> LookAnswer {
    if !is_look_tool(&named.tool) {
        let reason = format!(
            "line {line}: `{}` is not offered in compose (only read, search, and read-only kb)",
            named.tool
        );
        record_look(
            parent,
            (index, line),
            (&named.tool, &named.subject),
            ("refused", "", 0),
            ports,
        );
        return LookAnswer::Error(reason);
    }
    let (look_call, wants) = match resolve_look_wants(parent, (index, line), named, ports) {
        Ok(pair) => pair,
        Err(ans) => return ans,
    };
    let allowed = match admit_look(
        driver,
        parent,
        (index, line),
        (&look_call, &wants),
        engine,
        ports,
        (aside, shown),
    ) {
        Ok(allowed) => allowed,
        Err(ans) => return ans,
    };
    let ans = ports.tools.run_compose_look(&look_call, &allowed);
    let meta = match &ans {
        LookAnswer::Ok { digest, bytes, .. } => ("ok", digest.as_str(), *bytes),
        LookAnswer::Error(_) => ("error", "", 0),
        LookAnswer::Stopped(_) => ("stopped", "", 0),
    };
    record_look(
        parent,
        (index, line),
        (&look_call.tool, &look_call.subject),
        meta,
        ports,
    );
    ans
}

fn resolve_look_wants(
    parent: &Call,
    (index, line): (usize, u32),
    named: crate::event::Named,
    ports: &mut Ports<'_>,
) -> Result<(Call, Wants), LookAnswer> {
    let wanted = aside::asked_of(parent.agent, named, ports.tools);
    let look_call = wanted.asked(parent.agent);
    let wants = match wanted.wants.as_ref() {
        Some(Ok(wants)) => (**wants).clone(),
        Some(Err(why)) => {
            record_look(
                parent,
                (index, line),
                (&look_call.tool, &look_call.subject),
                ("refused", "", 0),
                ports,
            );
            return Err(LookAnswer::Error(why.clone()));
        }
        None => {
            let why = format!("no tool named `{}`", look_call.tool);
            record_look(
                parent,
                (index, line),
                (&look_call.tool, &look_call.subject),
                ("refused", "", 0),
                ports,
            );
            return Err(LookAnswer::Error(why));
        }
    };
    Ok((look_call, wants))
}

fn admit_look(
    driver: &mut Driver,
    parent: &Call,
    (index, line): (usize, u32),
    (look_call, wants): (&Call, &Wants),
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    (aside, shown): (&mut Option<&mut Aside<'_>>, &mut Vec<View>),
) -> Result<Allowed, LookAnswer> {
    let policy_verdict = ports.policy.consult_compose_look(parent.agent, look_call);
    let decision = judge_look(
        engine,
        (parent.agent, parent.id),
        look_call,
        wants,
        &policy_verdict,
    );
    match decision {
        ComposeDecision::Allow(allowed) => Ok(allowed),
        ComposeDecision::Deny(reason) => {
            record_look(
                parent,
                (index, line),
                (&look_call.tool, &look_call.subject),
                ("refused", "", 0),
                ports,
            );
            Err(LookAnswer::Error(reason))
        }
        ComposeDecision::Ask {
            request,
            digest,
            rung,
            view,
            asked,
        } => match ask_operator(
            driver,
            (parent, look_call, wants),
            (request, &digest, &rung, view, &asked),
            engine,
            ports,
            (aside, shown),
        ) {
            Ok(allowed) => Ok(allowed),
            Err(ComposeAskFail::Refused(reason)) => {
                record_look(
                    parent,
                    (index, line),
                    (&look_call.tool, &look_call.subject),
                    ("refused", "", 0),
                    ports,
                );
                Err(LookAnswer::Error(reason))
            }
            Err(ComposeAskFail::Stopped(reason)) => {
                record_look(
                    parent,
                    (index, line),
                    (&look_call.tool, &look_call.subject),
                    ("stopped", "", 0),
                    ports,
                );
                Err(LookAnswer::Stopped(reason))
            }
        },
    }
}

fn ask_operator(
    driver: &mut Driver,
    (parent, look_call, wants): (&Call, &Call, &Wants),
    (request, digest, rung, view, asked): (
        RequestId,
        &str,
        &str,
        View,
        &[writfold_core::native::authority::Effect],
    ),
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    (aside, shown): (&mut Option<&mut Aside<'_>>, &mut Vec<View>),
) -> Result<Allowed, ComposeAskFail> {
    if let Some(journal) = ports.journal.as_deref_mut() {
        let _ = journal.asked(request, parent.agent, parent.id, rung);
    }
    let Some(edge) = aside.as_deref_mut() else {
        shown.push(view);
        return Err(ComposeAskFail::Refused(
            "it needs the operator's approval and there is no interactive edge".into(),
        ));
    };
    (edge.show)(vec![view]);
    loop {
        match (edge.heard)(None) {
            Heard::Event(Event::Interrupt { agent }) if agent == parent.agent => {
                (edge.show)(vec![View::Closed {
                    request,
                    how: Closure::Withdrawn,
                    answer: None,
                }]);
                driver.interrupt(agent);
                return Err(ComposeAskFail::Stopped("interrupted by operator".into()));
            }
            Heard::Event(ev @ Event::OperatorAnswer { .. }) => {
                let Event::OperatorAnswer {
                    request: req_id,
                    answer,
                    said,
                    folders,
                    digest: ans_digest,
                    ..
                } = &ev
                else {
                    continue;
                };
                if *req_id != request || ans_digest != digest {
                    driver.push(ev);
                    continue;
                }
                let mut note_views = Vec::new();
                driver.note(&ev, ports.journal.as_deref_mut(), &mut note_views);
                let mut cmds = Vec::new();
                let res = answer_ask(
                    engine,
                    look_call,
                    wants,
                    asked,
                    (*answer, *folders, said.as_deref()),
                    &mut cmds,
                );
                let mut close_views = vec![View::Closed {
                    request,
                    how: Closure::Answered,
                    answer: Some((*answer, said.clone())),
                }];
                for cmd in cmds {
                    driver.carry_out(cmd, engine, ports, &mut close_views);
                }
                close_views.extend(note_views);
                (edge.show)(close_views);
                return res.map_err(ComposeAskFail::Refused);
            }
            Heard::Event(other) => driver.push(other),
            Heard::Woken | Heard::Due | Heard::Yield => {}
        }
    }
}

fn record_look(
    parent: &Call,
    (index, line): (usize, u32),
    (tool, subject): (&str, &str),
    (status, digest, bytes): (&str, &str, usize),
    ports: &mut Ports<'_>,
) {
    if let Some(journal) = ports.journal.as_deref_mut() {
        let record = ComposeLook {
            index,
            line,
            tool: tool.to_owned(),
            subject: subject.to_owned(),
            status: status.to_owned(),
            digest: digest.to_owned(),
            bytes,
        };
        let _ = journal.compose_look(parent.id, parent.agent, &record);
    }
}

enum ComposeAskFail {
    Refused(String),
    Stopped(String),
}
