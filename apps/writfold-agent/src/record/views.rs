//! Serializable mirror of engine [`View`]s for `WRITFOLD_RECORD` (#1797).
use serde::{Deserialize, Serialize};
use writfold_harness::{
    event::{Mode, Spent, Tree, View},
    id::AgentId,
    turn::Ended,
};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "v", rename_all = "snake_case")]
pub enum RecView {
    AgentAdded {
        agent: u32,
        parent: Option<u32>,
        name: String,
    },
    AgentStatus {
        agent: u32,
        status: String,
    },
    Prompt {
        agent: u32,
        text: String,
        places: Vec<(usize, usize)>,
    },
    Text {
        agent: u32,
        text: String,
    },
    Delta {
        agent: u32,
        text: String,
    },
    Notice {
        agent: u32,
        text: String,
    },
    Injected {
        agent: u32,
        source: String,
        text: String,
    },
    Branch {
        branch: Option<String>,
    },
    Tree {
        kind: String,
        changed: u64,
        ahead: u64,
        behind: u64,
    },
    Model {
        id: String,
        effort: Option<String>,
    },
    Mode {
        mode: String,
        cycle: bool,
        ceiling: String,
        open_kept: bool,
        network: bool,
    },
    Usage {
        agent: u32,
        requests: u64,
        answered: u64,
        failed: u64,
        granted: Option<u64>,
        total: Option<u64>,
        input: Option<u64>,
        output: Option<u64>,
        cached: Option<u64>,
        written: Option<u64>,
        after: Option<u64>,
        context: Option<u64>,
    },
    TurnEnded {
        agent: u32,
        how: String,
    },
    Asked {
        request: u64,
        agent: u32,
        call: u64,
        place: usize,
        tool: String,
        subject: String,
    },
    Closed {
        request: u64,
        how: String,
    },
    Owes {
        agent: u32,
        what: Option<String>,
    },
    Waiting {
        texts: Vec<String>,
    },
    Other,
}

fn mode_name(mode: Mode) -> String {
    match mode {
        Mode::Confirm => "confirm",
        Mode::Auto => "auto",
        Mode::Flow => "flow",
        Mode::Open => "open",
    }
    .to_owned()
}

fn ended_name(how: Ended) -> String {
    match how {
        Ended::Settled => "settled",
        Ended::Unsettled => "unsettled",
        Ended::Declined => "declined",
        Ended::Held => "held",
        Ended::Interrupted => "interrupted",
    }
    .to_owned()
}

fn from_tree(tree: Tree) -> RecView {
    match tree {
        Tree::Unknown => RecView::Tree {
            kind: "unknown".to_owned(),
            changed: 0,
            ahead: 0,
            behind: 0,
        },
        Tree::Uncounted => RecView::Tree {
            kind: "uncounted".to_owned(),
            changed: 0,
            ahead: 0,
            behind: 0,
        },
        Tree::Counted {
            changed,
            ahead,
            behind,
        } => RecView::Tree {
            kind: "counted".to_owned(),
            changed,
            ahead,
            behind,
        },
    }
}

fn from_usage(agent: AgentId, spent: &Spent, context: Option<u64>) -> RecView {
    RecView::Usage {
        agent: agent.0,
        requests: spent.requests,
        answered: spent.answered,
        failed: spent.failed,
        granted: spent.granted,
        total: spent.used.total,
        input: spent.used.input,
        output: spent.used.output,
        cached: spent.used.cached,
        written: spent.used.written,
        after: spent.used.after,
        context,
    }
}

fn from_view_meta(view: &View) -> RecView {
    match view {
        View::Branch(branch) => RecView::Branch {
            branch: branch.clone(),
        },
        View::Tree(tree) => from_tree(*tree),
        View::Model(choice) => RecView::Model {
            id: choice.id.clone(),
            effort: choice.effort.clone(),
        },
        View::Mode(s) => RecView::Mode {
            mode: mode_name(s.mode),
            cycle: s.cycle,
            ceiling: mode_name(s.ceiling),
            open_kept: s.open_kept,
            network: s.network,
        },
        View::Usage {
            agent,
            spent,
            context,
        } => from_usage(*agent, spent, *context),
        View::TurnEnded { agent, how } => RecView::TurnEnded {
            agent: agent.0,
            how: ended_name(*how),
        },
        View::Asked {
            request,
            agent,
            call,
            place,
            tool,
            subject,
            ..
        } => RecView::Asked {
            request: request.0,
            agent: agent.0,
            call: call.0,
            place: *place,
            tool: tool.clone(),
            subject: subject.clone(),
        },
        View::Closed { request, how, .. } => RecView::Closed {
            request: request.0,
            how: format!("{how:?}"),
        },
        View::Owes { agent, what } => RecView::Owes {
            agent: agent.0,
            what: what.clone(),
        },
        View::Waiting { texts, .. } => RecView::Waiting {
            texts: texts.clone(),
        },
        _ => RecView::Other,
    }
}

impl RecView {
    pub fn from_view(view: &View) -> Self {
        match view {
            View::AgentAdded {
                agent,
                parent,
                name,
            } => RecView::AgentAdded {
                agent: agent.0,
                parent: parent.map(|p| p.0),
                name: name.clone(),
            },
            View::AgentStatus { agent, status } => RecView::AgentStatus {
                agent: agent.0,
                status: status.clone(),
            },
            View::Prompt {
                agent,
                text,
                places,
                ..
            } => RecView::Prompt {
                agent: agent.0,
                text: text.clone(),
                places: places.clone(),
            },
            View::Text { agent, text } => RecView::Text {
                agent: agent.0,
                text: text.clone(),
            },
            View::Delta { agent, text } => RecView::Delta {
                agent: agent.0,
                text: text.clone(),
            },
            View::Notice { agent, text } => RecView::Notice {
                agent: agent.0,
                text: text.clone(),
            },
            View::Injected {
                agent,
                source,
                text,
            } => RecView::Injected {
                agent: agent.0,
                source: source.clone(),
                text: text.clone(),
            },
            other => from_view_meta(other),
        }
    }
}
