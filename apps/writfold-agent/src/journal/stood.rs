//! Where a session stands (#849): the host's own journal line, no event of
//! the engine. The journals of every work tree that uses one KB are in one
//! folder, so a journal says whose it is; and a resumed session is told what
//! moved while it was closed. Written when the session starts and when a
//! turn ends, and only when it changed.
use serde_json::{Value, json};

/// Where a session stands.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Stood {
    /// The top of the work tree the session works in.
    pub tree: String,
    pub run: String,
    /// The commit and the branch; none outside a repository.
    pub head: Option<String>,
    pub branch: Option<String>,
    /// The digest of the policy the session is pinned to.
    pub policy: String,
}

impl Stood {
    pub(super) fn encode(&self) -> Value {
        json!({"stood": {"tree": self.tree, "run": self.run, "head": self.head,
                         "branch": self.branch, "policy": self.policy}})
    }

    pub(super) fn decode(value: &Value) -> Result<Self, String> {
        let maybe = |key: &str| value[key].as_str().map(str::to_owned);
        Ok(Stood {
            tree: super::decode::text(value, "tree")?,
            run: super::decode::text(value, "run")?,
            head: maybe("head"),
            branch: maybe("branch"),
            policy: super::decode::text(value, "policy")?,
        })
    }

    /// The journal's first line, when it says where the session stands: the
    /// list tells whose a journal is without reading the rest.
    pub fn first(line: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(line).ok()?;
        Stood::decode(value.get("stood")?).ok()
    }

    /// What is not as it was `then`, a line each.
    pub fn moved(&self, then: &Stood) -> Vec<String> {
        let short = |id: &Option<String>| {
            id.as_ref().map_or_else(
                || "none".to_owned(),
                |id| id.chars().take(7).collect::<String>(),
            )
        };
        let name = |name: &Option<String>| name.clone().unwrap_or_else(|| "none".to_owned());
        let mut out = Vec::new();
        if self.branch != then.branch {
            let (was, is) = (name(&then.branch), name(&self.branch));
            out.push(format!(
                "while it was closed the branch moved: {was} → {is}"
            ));
        }
        if self.head != then.head {
            let (was, is) = (short(&then.head), short(&self.head));
            out.push(format!("while it was closed HEAD moved: {was} → {is}"));
        }
        if self.policy != then.policy {
            out.push(
                "while it was closed the policy changed: the session runs under it as it is now"
                    .to_owned(),
            );
        }
        out
    }
}
