//! The first rows of a session (#913, #952, #984): its name and version,
//! the model and how the session is signed in, where it works, any wrong-place
//! or missing-KB warning, the chosen KB/run line, and two hints. A fact the
//! host does not hold is left out.
use super::{BlockKind, Scene, block};
use crate::line::Tone;
use writfold_harness::id::AgentId;

/// The hints under a session's first rows. Each names what exists.
pub const HINTS: &str = "/help for commands \u{b7} S-TAB changes how much you are asked";

/// The row of a session nobody is signed in to (#1153).
pub const SIGNED_OUT: &str = "not signed in \u{b7} /login";

/// The row of a session started in a folder that is not a Git repository (#952).
pub const NOT_REPO: &str = "not a repository: no branch, no /diff and no commit, and a child cannot have a tree of its own";

/// The row of a session started with no KB (#984).
pub const NO_KB: &str = "no KB: nothing is recorded \u{b7} run writfold kb init ~/kb to create one";

/// The tone of one row under a session's first head, or under another host
/// block: dim, except for warnings (sign-in, non-repository, missing KB).
pub(crate) fn tone(head: &str, row: &str) -> Tone {
    match head.starts_with("Writfold ") && (row == SIGNED_OUT || row == NOT_REPO || row == NO_KB) {
        true => Tone::Warn,
        false => Tone::Dim,
    }
}

/// What the host knows of a session that opens.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Opening {
    pub version: String,
    pub model: String,
    /// Requests use the operator's ChatGPT plan.
    pub plan: bool,
    /// Nobody is signed in: no request can be made yet.
    pub signed_out: bool,
    /// The work tree, `~/` for the home folder.
    pub folder: String,
    pub branch: Option<String>,
    /// The folder is not a Git repository (#952).
    pub not_repo: bool,
    /// No KB exists for this session (#984).
    pub no_kb: bool,
    /// The KB and run chosen for this session, drawn inside full screen (#984).
    pub kb_line: Option<String>,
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
        self.start_meta.opened_with.clone_from(&with.model);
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
        rows.extend(with.not_repo.then(|| NOT_REPO.to_owned()));
        rows.extend(with.no_kb.then(|| NO_KB.to_owned()));
        rows.extend(with.kb_line.iter().cloned());
        rows.extend(with.signed_out.then(|| SIGNED_OUT.to_owned()));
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
    fn not_repo_and_no_kb_rows_render_in_warning_tone() {
        let mut scene = Scene::default();
        scene.opened(&Opening {
            version: "0.7.0".into(),
            model: "gpt-6.3-astra".into(),
            folder: "~/notes".into(),
            not_repo: true,
            no_kb: true,
            kb_line: Some("KB ~/kb, run run-1 (new)".into()),
            hints: true,
            ..Opening::default()
        });
        let block = &scene.blocks[0];
        assert!(block.body.contains(NOT_REPO));
        assert!(block.body.contains(NO_KB));
        assert!(block.body.contains("KB ~/kb, run run-1 (new)"));
        assert_eq!(tone(&block.head, NOT_REPO), Tone::Warn);
        assert_eq!(tone(&block.head, NO_KB), Tone::Warn);
        assert_eq!(tone(&block.head, "KB ~/kb, run run-1 (new)"), Tone::Dim);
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
