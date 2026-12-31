//! The `worktree` tool (#1294): a new branch and its worktree, made by the
//! host.
use super::{function, string};
use serde_json::{Value, json};

pub(super) fn definition() -> Value {
    let text = |about: &str| json!({"type": "string", "description": about});
    function(
        "worktree",
        "Make a new branch and its worktree beside a repository, or remove an existing clean linked worktree (`remove: true`, leaving its branch). A contained command cannot write `.git`, so `git worktree` in `run` is refused: use this. The host runs it as the operator, after the operator says yes, with no hooks. A new folder becomes a work folder: read, edit, run and commit in it by full paths. Fetches nothing.",
        &json!({"repository": text("optional: the full path of a work folder or a folder shown read-only; left out, the work tree's repository"),
                    "branch": text("the new branch (required unless `remove: true`)"),
                    "base": text("optional: a commit or ref that exists here; HEAD when left out"),
                    "path": text("the new folder beside the repository, or the existing linked worktree path to remove"),
                    "remove": {"type": "boolean", "description": "optional: true to remove an existing clean linked worktree at `path`; its branch stays"}}),
        &["path"],
    )
}

/// The call's subject, the folder, and its arguments.
pub(super) fn args(value: &Value) -> Result<(String, String), String> {
    let optional = |key: &str| match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => string(value, key).map(Some),
    };
    let path = string(value, "path")?;
    let remove = match value.get("remove") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or("worktree: `remove` must be a boolean")?,
    };
    if remove {
        let args = json!({"repository": optional("repository")?, "path": path, "remove": true});
        return Ok((path, args.to_string()));
    }
    let args = json!({"repository": optional("repository")?, "branch": string(value, "branch")?,
                      "base": optional("base")?, "path": path});
    Ok((path, args.to_string()))
}

pub(super) fn push_definition() -> Value {
    let text = |about: &str| json!({"type": "string", "description": about});
    function(
        "push",
        "Push one local branch to one remote as the operator, outside the sandbox, with every hook off and never forced. `git push` in `run` is refused: use this. Asked as publishing every time unless the operator's harness file holds it.",
        &json!({"branch": text("the existing local branch to push"),
                "remote": text("optional: the remote to push to; left out, the branch's upstream remote, else the only remote"),
                "repository": text("optional: full path of a work folder; left out, the work tree")}),
        &["branch"],
    )
}

pub(super) fn push_args(value: &Value) -> Result<(String, String), String> {
    let optional = |key: &str| match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => string(value, key).map(Some),
    };
    let branch = string(value, "branch")?;
    let remote = optional("remote")?;
    let repository = optional("repository")?;
    let subject = match &remote {
        Some(remote) => format!("{remote}/{branch}"),
        None => branch.clone(),
    };
    let args = json!({"branch": branch, "remote": remote, "repository": repository});
    Ok((subject, args.to_string()))
}

pub(super) fn forward_definition() -> Value {
    let text = |about: &str| json!({"type": "string", "description": about});
    function(
        "forward",
        "Fast-forward the branch checked out in the work tree or a work folder to a ref or commit already present locally, with every hook off. `git merge --ff-only`, `git pull --ff-only` and `git rebase` in `run` are refused: use this. Fetches nothing and never rewrites history.",
        &json!({"to": text("the local ref or commit to fast-forward the checked-out branch to"),
                "repository": text("optional: full path of a work folder; left out, the work tree")}),
        &["to"],
    )
}

pub(super) fn forward_args(value: &Value) -> Result<(String, String), String> {
    let optional = |key: &str| match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => string(value, key).map(Some),
    };
    let to = string(value, "to")?;
    let repository = optional("repository")?;
    let args = json!({"to": to, "repository": repository});
    Ok((to, args.to_string()))
}

pub(super) fn merge_definition() -> Value {
    let text = |about: &str| json!({"type": "string", "description": about});
    function(
        "merge",
        "Unified local merge with every hook off: `from: \"change:N\"` takes a `compose`-proposed change whole (refusing whole if any edited or read file has moved; `/undo` takes it back), `how: \"forward\"` fast-forwards the checked-out branch via atomic update-ref, `how: \"merge\"` performs a clean off-ref commit-tree + update-ref merge (refusing any conflict or moved tip without touching files), and `how: \"adopt\"` adopts a finished child's worktree changes. Fetches nothing and never rewrites history.",
        &json!({
            "how": {"type": "string", "enum": ["forward", "merge", "adopt", "change"], "description": "how to integrate: forward, merge, adopt, or change (optional when `from` is `change:N` or `agent:N`)"},
            "from": text("source proposal (`change:N`), local ref/commit (for forward or merge), or child id (for adopt)"),
            "to": text("optional alias for `from` when `how` is `forward`"),
            "message": text("optional commit message when `how` is `merge`"),
            "repository": text("optional: full path of a work folder; left out, the work tree")
        }),
        &[],
    )
}

pub(super) fn merge_args(value: &Value) -> Result<(String, String), String> {
    let optional = |key: &str| match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => string(value, key).map(Some),
    };
    let from = optional("from")?
        .or(optional("to")?)
        .ok_or("merge: give `from` (or `to` for forward)")?;
    let how = match optional("how")? {
        Some(how) => {
            if !matches!(how.as_str(), "forward" | "merge" | "adopt" | "change") {
                return Err(format!(
                    "merge: `how` must be \"forward\", \"merge\", \"adopt\", or \"change\", not {how:?}"
                ));
            }
            how
        }
        None if from.starts_with("change:") => "change".to_owned(),
        None if from.starts_with("agent:") => "adopt".to_owned(),
        None => {
            return Err(
                "merge: give `how` (\"forward\", \"merge\", \"adopt\", or \"change\")".into(),
            );
        }
    };
    let message = optional("message")?;
    let repository = optional("repository")?;
    let args = json!({"how": how, "from": from, "message": message, "repository": repository});
    Ok((from, args.to_string()))
}
