//! What the agents have spent, and what the operator asked to be told
//! (#850).
use super::{Block, BlockKind, Fact, Scene, block};
use crate::drawn::drawn;
use crate::live::tokens;
use writfold_harness::{
    event::{Compacted, Spent, View},
    id::AgentId,
};

fn plural(count: usize, what: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {what}{s}")
}

fn commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, ch) in digits.chars().rev().enumerate() {
        if at > 0 && at % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

/// Whether `agent` shares the main agent's provider prefix (bare ids
/// share the default provider).
fn same_provider_as_main(scene: &Scene, agent: AgentId) -> bool {
    let prefix = |who: AgentId| {
        let id = scene
            .models
            .get(&who)
            .map(|(choice, _)| choice.id.as_str())
            .or_else(|| {
                (who == AgentId::MAIN)
                    .then(|| scene.model.as_ref().map(|c| c.id.as_str()))
                    .flatten()
            })
            .unwrap_or("");
        id.split_once('/').map_or("", |(p, _)| p)
    };
    prefix(agent).eq_ignore_ascii_case(prefix(AgentId::MAIN))
}

impl Scene {
    /// What a response counted, and the limits it stated.
    pub(super) fn responded(&mut self, view: &View) {
        if let View::Usage {
            agent,
            spent,
            context,
        } = view
        {
            self.usage(*agent, *spent, *context);
        }
        if let View::Limits {
            agent,
            request,
            stated,
        } = view
        {
            if let Some(row) = self.agents.iter_mut().find(|r| r.agent == *agent) {
                row.limits = Some((*request, stated.clone()));
            }
            if *agent == AgentId::MAIN || same_provider_as_main(self, *agent) {
                self.limits = Some((*agent, *request, stated.clone()));
            }
        }
    }

    fn usage(&mut self, agent: AgentId, spent: Spent, context: Option<u64>) {
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.tokens = spent.used.total;
            let before = std::mem::replace(&mut row.spent, spent);
            row.context = context;
            if before.answered == 0
                && spent.answered == 1
                && row.first_input.is_none()
                && let Some(input) = spent.used.input
            {
                row.first_input = Some(input);
            }
            self.count_on_model(agent, spent, before);
        }
    }

    /// A cut that was made, as a report: what went, what stayed, and that a
    /// summary is not a record.
    pub(super) fn compacted(&mut self, agent: AgentId, cut: &Compacted) {
        let fact = |label: &str, text: String| Fact {
            label: label.to_owned(),
            text,
            short: None,
        };
        let why = if cut.asked {
            "asked by you"
        } else if cut.inside {
            "inside a turn"
        } else {
            "the context had reached its limit"
        };
        let was = if cut.estimated > 0 {
            let reported = cut.was.unwrap_or(0);
            let total = reported.saturating_add(cut.estimated);
            format!(
                "; the context held about {} tokens: {} reported, the rest estimated",
                commas(total),
                commas(reported)
            )
        } else {
            cut.was
                .map(|held| format!("; the context held {}", tokens(held)))
                .unwrap_or_default()
        };
        let items = plural(cut.dropped, "item");
        let prompts = plural(cut.prompts, "earlier prompt");
        let mut facts = vec![
            fact("dropped", format!("{items}{was}")),
            fact(
                "kept",
                format!("the newest items and your {prompts}, unchanged"),
            ),
            fact(
                "summary",
                match &cut.summary {
                    Ok(size) => {
                        format!("{size} characters, written by the model: derived, not evidence")
                    }
                    Err(why) => format!("no summary: {}", crate::decide::escape(why)),
                },
            ),
        ];
        if !cut.rows.is_empty() {
            facts.push(fact("put back", cut.rows.join(", ")));
        }
        facts.push(fact(
            "reads",
            "a read made before the cut is no credit for an edit".to_owned(),
        ));
        self.report(&format!("context cut · {why}"), facts);
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.context = None;
        }
    }

    /// One dim row the host adds to the main transcript.
    pub fn note(&mut self, words: &str) {
        self.push(block(
            AgentId::MAIN,
            BlockKind::Notice,
            words.to_owned(),
            false,
        ));
    }

    /// The line that closes a turn. One that did not go well is marked so
    /// that its first words are toned.
    pub fn closing_note(&mut self, words: &str) {
        self.note(words);
        if let Some(block) = self.blocks.last_mut() {
            block.failed = crate::closing::ill(words);
        }
    }

    /// The tokens an agent's context holds, as far as its model has said.
    pub fn context(&self, agent: AgentId) -> Option<u64> {
        (self.agents.iter()).find(|row| row.agent == agent)?.context
    }

    pub(super) fn request_failed(&mut self, agent: AgentId, request: u64, reason: &str) {
        // Esc is the operator's act, not a fault of the model.
        let text = if reason == "interrupted" {
            reason.to_owned()
        } else {
            self.broke.insert(agent);
            let way = self.way_back(agent, reason);
            format!("the model's response failed: {reason}{way}")
        };
        self.push(block(agent, BlockKind::Notice, drawn(&text), false));
        self.failed.push((agent, request, reason.to_owned()));
    }

    /// What the row of a refused request adds, the first time in a
    /// session: the request is refused again while it holds the same, and
    /// a rewind takes that out. Only the main agent can be rewound.
    fn way_back(&self, agent: AgentId, reason: &str) -> &'static str {
        let refused = |why: &str| {
            ["400", "413", "422"]
                .iter()
                .any(|code| why.starts_with(&format!("the provider answered {code}:")))
        };
        let said = (self.failed.iter()).any(|(who, _, why)| *who == agent && refused(why));
        if agent != AgentId::MAIN || !refused(reason) || said {
            return "";
        }
        "\nif it stays refused: esc esc on an empty prompt goes back to before an earlier message"
    }

    /// The main agent holds `skill` from now on.
    pub(super) fn holds(&mut self, agent: AgentId, skill: Option<&str>) {
        if agent == AgentId::MAIN {
            self.loaded.extend(skill.map(str::to_owned));
        }
    }

    pub(super) fn operator_loaded(&mut self, skill: &str, text: &str) {
        self.injected(AgentId::MAIN, &format!("skill:{skill}"), text);
        if let Some(block) = self.blocks.last_mut() {
            block.head.push_str(" · loaded by you");
        }
    }

    /// Put a report under what is shown. It is the operator's alone: no
    /// event, no journal line, nothing for the model. A reply being written
    /// goes on in its own block, above it.
    pub fn report(&mut self, title: &str, facts: Vec<Fact>) {
        self.blocks.push(Block {
            facts,
            ..block(AgentId::MAIN, BlockKind::Report, title.to_owned(), false)
        });
    }
}
