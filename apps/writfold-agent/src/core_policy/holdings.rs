//! The skills the main agent's conversation holds (#1189), followed from
//! what the engine shows: a live session's views and a resumed session's
//! replayed ones are read the same way. A load belongs to the prompts
//! before it, so a rewind to before them takes it back.
use std::collections::BTreeMap;
use writfold_harness::{
    event::View,
    id::{AgentId, CallId},
    tool::Status,
};

#[derive(Default)]
pub(crate) struct Holdings {
    /// The main agent's prompts so far.
    prompts: usize,
    /// Its `skill` calls that have not finished.
    calls: BTreeMap<CallId, String>,
    /// Each skill held, with the prompts there were when it was first given.
    loaded: BTreeMap<String, usize>,
}

impl Holdings {
    /// The skills held.
    pub(crate) fn skills(&self) -> impl Iterator<Item = &str> {
        self.loaded.keys().map(String::as_str)
    }

    pub(crate) fn holds(&self, id: &str) -> bool {
        self.loaded.contains_key(id)
    }

    /// Follow one view; `true` when the conversation went back.
    pub(crate) fn saw(&mut self, view: &View) -> bool {
        if let View::Prompt { agent, .. } = view
            && *agent == AgentId::MAIN
        {
            self.prompts = self.prompts.saturating_add(1);
        } else if let View::Loaded { skill, .. } = view {
            self.given(skill);
        } else if let View::Injected { agent, source, .. } = view
            && *agent == AgentId::MAIN
            && let Some(id) = source.strip_prefix("skill:")
        {
            self.given(id);
        } else if let View::CallStarted {
            agent,
            call,
            tool,
            subject,
        } = view
            && *agent == AgentId::MAIN
            && tool == "skill"
        {
            self.calls.insert(*call, subject.trim().to_owned());
        } else if let View::CallFinished { call, status, .. } = view {
            if let Some(id) = self.calls.remove(call)
                && *status == Status::Ok
            {
                self.given(&id);
            }
        } else if let View::Rewound { agent, keep } = view
            && *agent == AgentId::MAIN
        {
            self.loaded.retain(|_, at| *at <= *keep);
            self.prompts = *keep;
            return true;
        }
        false
    }

    fn given(&mut self, id: &str) {
        self.loaded.entry(id.to_owned()).or_insert(self.prompts);
    }
}
