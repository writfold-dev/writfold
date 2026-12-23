//! The first rows of a session (#913): its name and version, the model and
//! how the session is signed in, where it works, and two hints. A fact the
//! host does not hold is left out.
use super::{BlockKind, Scene, block};
use writfold_harness::id::AgentId;

/// The hints under a session's first rows. Each names what exists.
pub const HINTS: &str = "/help for commands \u{b7} shift+tab asks before each change";

/// What the host knows of a session that opens.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Opening {
    pub version: String,
    pub model: String,
    /// Requests use the operator's ChatGPT plan.
    pub plan: bool,
    /// The work tree, `~/` for the home folder.
    pub folder: String,
    pub branch: Option<String>,
    /// The earlier session this one goes on with.
    pub resumed: Option<String>,
    /// The session `/new` left.
    pub left: Option<String>,
    pub hints: bool,
}

impl Scene {
    /// A host block with these rows: what came of a report's send (#890).
    pub fn reported(&mut self, head: &str, rows: &[String]) {
        let rows: Vec<String> = rows.iter().map(|row| crate::decide::escape(row)).collect();
        let mut fresh = block(AgentId::MAIN, BlockKind::Host, head.to_owned(), false);
        fresh.lines = rows.len();
        fresh.body = rows.join("\n");
        self.push(fresh);
    }

    /// Write the first rows, once.
    pub fn opened(&mut self, with: &Opening) {
        let facts = [
            Some(with.model.as_str()),
            with.plan.then_some("Using ChatGPT plan"),
            Some(with.folder.as_str()),
            with.branch.as_deref(),
        ];
        let facts: Vec<&str> = (facts.into_iter().flatten())
            .filter(|fact| !fact.is_empty())
            .collect();
        let mut rows = vec![facts.join(" \u{b7} ")];
        rows.extend(with.resumed.as_ref().map(|id| format!("resumed {id}")));
        rows.extend((with.left.as_ref()).map(|id| format!("left {id}; /resume finds it")));
        rows.extend(with.hints.then(|| HINTS.to_owned()));
        let head = format!("Writfold {}", with.version);
        let mut fresh = block(AgentId::MAIN, BlockKind::Host, head, false);
        fresh.lines = rows.len();
        fresh.body = rows.join("\n");
        self.push(fresh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slash;

    #[test]
    fn a_fact_the_host_does_not_hold_is_left_out() {
        let mut scene = Scene::default();
        scene.opened(&Opening {
            version: "1.2.3".into(),
            model: "m".into(),
            folder: "~/w".into(),
            left: Some("s-1".into()),
            ..Opening::default()
        });
        let block = scene.blocks.last();
        assert_eq!(
            block.map(|block| (block.head.as_str(), block.body.as_str())),
            Some(("Writfold 1.2.3", "m \u{b7} ~/w\nleft s-1; /resume finds it"))
        );
    }

    #[test]
    fn the_hints_name_a_command_and_a_key_that_exist() {
        assert!(slash::names().any(|name| HINTS.starts_with(name)));
        let prompt = crate::status::Held::Prompt {
            working: false,
            rows: false,
        };
        let keys = crate::status::hints(prompt);
        assert!(keys.iter().any(|hint| HINTS.contains(hint.keys)));
    }
}
