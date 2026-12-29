//! What the loop asks of the session in more than one line: `/settle` and
//! `/model`, and what it has heard back.
use super::*;

/// Apply the views that came in: whether the main agent is at work, and
/// whether any came.
pub(super) fn heard(
    (scene, present): (&mut Scene, &mut Present),
    live: &Live,
    mut busy: bool,
) -> (bool, bool) {
    let mut came = false;
    let stood = (busy, scene.front().is_some());
    while let Ok(views) = live.views.try_recv() {
        for view in &views {
            scene.apply(present.heard_of(view));
        }
        busy = scene.working(AgentId::MAIN);
        present.clock.mark(Cause::Stream);
        came = true;
    }
    // The operator waits for the turn an Enter starts, and for a box.
    let stands = (busy, scene.front().is_some());
    if (stands.0 && !stood.0) || (stands.1 && !stood.1) {
        present.clock.mark(Cause::Input);
    }
    (busy, came)
}

/// `/settle`: asked of the session once nothing runs and no box is open.
pub(super) fn settle(present: &mut Present, (scene, busy): (&Scene, bool), live: &Live) {
    if busy || !scene.asks.is_empty() {
        let why = "a turn is running or a box is open: /settle works once it has ended";
        return present.say(why.to_owned());
    }
    let unsure = scene.unsure().iter();
    let unsure = unsure.map(|one| (one.call, one.head.clone())).collect();
    tell(live, Msg::Settle(unsure));
}

/// `/model ID`: taken for the next request, or why not.
pub(super) fn model(
    choice: ModelChoice,
    force: bool,
    (present, scene): (&mut Present, &mut Scene),
    live: &Live,
) {
    match present.refusal(&choice).filter(|_| !force) {
        Some(why) => scene.note(&escape(&why)),
        None => {
            let event = model_event(choice);
            if let Event::Model(sent) = &event {
                scene.kept = present.row_end.take().map(|end| (sent.clone(), end));
            }
            send(live, event);
        }
    }
    present.clock.mark(Cause::Input);
}

/// An agent and every agent below it, from the rows the scene keeps.
pub(in crate::live) fn subtree(scene: &Scene, root: AgentId) -> Vec<AgentId> {
    let mut found = vec![root];
    let mut at = 0;
    while let Some(parent) = found.get(at).copied() {
        let kids: Vec<AgentId> = (scene.agents.iter())
            .filter(|row| row.parent == Some(parent) && !found.contains(&row.agent))
            .map(|row| row.agent)
            .collect();
        found.extend(kids);
        at += 1;
    }
    found
}

/// Esc or `x`: stop the commands and in-flight request for `agent` and its subtree.
pub(super) fn stop(live: &Live, scene: &Scene, agent: AgentId) {
    let below = subtree(scene, agent);
    live.stops.stop_agents(&below);
    live.cancel.stop(agent, &below);
    send(live, Event::Interrupt { agent });
}
