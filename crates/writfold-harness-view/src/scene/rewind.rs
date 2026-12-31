//! What a rewind needs of the transcript (#454): the prompts the main agent
//! was given, in order, and the notice that the conversation went back.
use super::{BlockKind, PromptPaste, Scene, block};
use crate::drawn;
use writfold_harness::{event::PasteBlock, id::AgentId};

impl Scene {
    /// A prompt was submitted: it opens a turn, with its picked paths
    /// toned. The main agent's are kept for a rewind.
    pub(super) fn prompted(
        &mut self,
        agent: AgentId,
        text: &str,
        places: &[(usize, usize)],
        blocks: &[PasteBlock],
    ) {
        if agent == AgentId::MAIN {
            self.out_of_requests = None;
            self.clear_ended_tasks();
        }
        self.owed.retain(|(who, _)| *who != agent);
        if agent == AgentId::MAIN {
            self.prompts.push((text.to_owned(), blocks.to_vec()));
        }
        // The editor gets the prompt back as it was typed; the block draws it.
        let ends: Vec<usize> = places.iter().flat_map(|&(a, b)| [a, b]).collect();
        let shown = drawn::prompt(text, &ends);
        let mut prompt = super::block(agent, BlockKind::Prompt, shown.text, false);
        prompt.places = (shown.at.as_chunks::<2>().0.iter())
            .map(|&[from, to]| (from, to))
            .collect();
        prompt.named = shown.named;
        if !blocks.is_empty() {
            prompt.places = places.to_vec();
            prompt.paste = Some(PromptPaste {
                raw: text.to_owned(),
                blocks: blocks.to_vec(),
            });
        }
        self.push(prompt);
        self.status(agent, "thinking".to_owned(), true);
    }

    /// The conversation went back to before prompt `keep`.
    pub(super) fn rewound(&mut self, agent: AgentId, keep: usize) {
        if agent == AgentId::MAIN {
            self.prompts.truncate(keep);
            // What was loaded since may be gone from the conversation.
            self.loaded.clear();
        }
        let text = format!(
            "rewound: the conversation is back before prompt {}",
            keep.saturating_add(1)
        );
        self.push(block(agent, BlockKind::Notice, text, false));
    }
}
