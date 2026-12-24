//! The `worktree` tool (#1294): a new branch and its worktree, made by the
//! host.
use super::{function, string};
use serde_json::{Value, json};

pub(super) fn definition() -> Value {
    let text = |about: &str| json!({"type": "string", "description": about});
    function(
        "worktree",
        "Make a new branch and its worktree beside a repository. A contained command cannot write `.git`, so `git worktree add` in `run` is refused: use this. The host runs it as the operator, after the operator says yes, with no hooks. The new folder becomes a work folder: read, edit, run and commit in it by full paths. It removes no worktree and fetches nothing.",
        &json!({"repository": text("optional: the full path of a work folder; left out, the work tree's repository"),
                    "branch": text("the new branch"),
                    "base": text("optional: a commit or ref that exists here; HEAD when left out"),
                    "path": text("the new folder, beside the repository: ../NAME or a full path")}),
        &["branch", "path"],
    )
}

/// The call's subject, the new folder, and its arguments.
pub(super) fn args(value: &Value) -> Result<(String, String), String> {
    let optional = |key: &str| match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => string(value, key).map(Some),
    };
    let path = string(value, "path")?;
    let args = json!({"repository": optional("repository")?, "branch": string(value, "branch")?,
                      "base": optional("base")?, "path": path});
    Ok((path, args.to_string()))
}
