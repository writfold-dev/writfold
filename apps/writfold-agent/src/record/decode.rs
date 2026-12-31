//! Replay decoder from [`RecView`] back into engine [`View`]s (#1797).
use super::views::RecView;
use writfold_harness::{
    detail::Detail,
    event::{Closure, Mode, ModeShown, ModelChoice, Spent, Tree, Used, View},
    id::{AgentId, CallId, RequestId},
    turn::Ended,
};

fn parse_mode(name: &str) -> Mode {
    match name {
        "confirm" => Mode::Confirm,
        "flow" => Mode::Flow,
        "open" => Mode::Open,
        _ => Mode::Auto,
    }
}

fn parse_ended(name: &str) -> Ended {
    match name {
        "unsettled" => Ended::Unsettled,
        "declined" => Ended::Declined,
        "held" => Ended::Held,
        "interrupted" => Ended::Interrupted,
        _ => Ended::Settled,
    }
}

pub(super) fn to_view(rv: &RecView) -> Option<View> {
    Some(match rv {
        RecView::AgentAdded {
            agent,
            parent,
            name,
        } => View::AgentAdded {
            agent: AgentId(*agent),
            parent: parent.map(AgentId),
            name: name.clone(),
        },
        RecView::AgentStatus { agent, status } => View::AgentStatus {
            agent: AgentId(*agent),
            status: status.clone(),
        },
        RecView::Prompt {
            agent,
            text,
            places,
        } => View::Prompt {
            agent: AgentId(*agent),
            text: text.clone(),
            places: places.clone(),
            blocks: Vec::new(),
        },
        RecView::Text { agent, text } => View::Text {
            agent: AgentId(*agent),
            text: text.clone(),
        },
        RecView::Delta { agent, text } => View::Delta {
            agent: AgentId(*agent),
            text: text.clone(),
        },
        RecView::Notice { agent, text } => View::Notice {
            agent: AgentId(*agent),
            text: text.clone(),
        },
        RecView::Injected {
            agent,
            source,
            text,
        } => View::Injected {
            agent: AgentId(*agent),
            source: source.clone(),
            text: text.clone(),
        },
        other => return to_view_meta(other),
    })
}

fn to_view_meta(rv: &RecView) -> Option<View> {
    Some(match rv {
        RecView::Branch { branch } => View::Branch(branch.clone()),
        RecView::Tree {
            kind,
            changed,
            ahead,
            behind,
        } => View::Tree(match kind.as_str() {
            "counted" => Tree::Counted {
                changed: *changed,
                ahead: *ahead,
                behind: *behind,
            },
            "uncounted" => Tree::Uncounted,
            _ => Tree::Unknown,
        }),
        RecView::Model { id, effort } => View::Model(ModelChoice {
            id: id.clone(),
            effort: effort.clone(),
        }),
        RecView::Mode {
            mode,
            cycle,
            ceiling,
            open_kept,
            network,
        } => View::Mode(ModeShown {
            mode: parse_mode(mode),
            cycle: *cycle,
            ceiling: parse_mode(ceiling),
            open_kept: *open_kept,
            network: *network,
        }),
        RecView::TurnEnded { agent, how } => View::TurnEnded {
            agent: AgentId(*agent),
            how: parse_ended(how),
        },
        RecView::Asked {
            request,
            agent,
            call,
            place,
            tool,
            subject,
        } => View::Asked {
            request: RequestId(*request),
            agent: AgentId(*agent),
            call: CallId(*call),
            place: *place,
            tool: tool.clone(),
            subject: subject.clone(),
            argv: None,
            question: None,
            detail: Box::new(Detail::default()),
        },
        RecView::Closed { request, .. } => View::Closed {
            request: RequestId(*request),
            how: Closure::Answered,
            answer: None,
        },
        RecView::Owes { agent, what } => View::Owes {
            agent: AgentId(*agent),
            what: what.clone(),
        },
        RecView::Waiting { texts } => View::Waiting {
            texts: texts.clone(),
            blocks: Vec::new(),
        },
        other => return to_view_usage(other),
    })
}

fn to_view_usage(rv: &RecView) -> Option<View> {
    let RecView::Usage {
        agent,
        requests,
        answered,
        failed,
        granted,
        total,
        input,
        output,
        cached,
        written,
        after,
        context,
    } = rv
    else {
        return None;
    };
    Some(View::Usage {
        agent: AgentId(*agent),
        spent: Spent {
            requests: *requests,
            answered: *answered,
            failed: *failed,
            granted: *granted,
            used: Used {
                total: *total,
                input: *input,
                output: *output,
                cached: *cached,
                written: *written,
                after: *after,
            },
        },
        context: *context,
    })
}
