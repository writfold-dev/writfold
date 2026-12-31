//! A harness call as Core's neutral event (`writfold-event/1`): the form
//! `writfold kb guard check --from-event` reads, so one rule file judges a
//! call the same way under either host. Mapping only (tested).
use crate::core_policy::{CorePolicy, VIA};
use writfold_core::native::receipt::{Cover, Found, saw, search_saw};
use writfold_harness::did::Did;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Status};
use writfold_kb::guard::{
    binding::Binding,
    event::{Kind as EventKind, SiteEvent},
};

/// Whether a returned read may stand as a read of its file in the ledger
/// (`native::receipt::saw`: a failed read, or one whose coverage is
/// unknown, never witnesses a `saw:` requirement). Recording happens at
/// the post-tool site, so the result is recorded when this is asked.
pub fn witnesses(outcome: &Outcome) -> bool {
    let cover = match outcome.receipt.coverage {
        Coverage::Whole => Cover::Whole,
        Coverage::Partial { left } => Cover::Partial(usize::try_from(left).unwrap_or(usize::MAX)),
        Coverage::Unknown => Cover::Unknown,
    };
    outcome.status == Status::Ok && saw(cover, true, false)
}

/// The command line a `kb` call stands for, as a shell rule reads it: the
/// words the tool runs, so a rule judges what Core is given.
pub fn kb_command(subject: &str) -> String {
    let words = match crate::quoted::words(subject) {
        Ok(words) => (words.iter().map(|w| crate::quoted::shell_word(w)))
            .collect::<Vec<_>>()
            .join(" "),
        // Not run: an open quote.
        Err(_) => subject.trim().to_owned(),
    };
    format!("writfold kb {words}")
}

/// The command line a `commit` call stands for, its message quoted whole.
pub fn commit_command(args: &str) -> String {
    let message = (serde_json::from_str::<serde_json::Value>(args).ok())
        .and_then(|args| args["message"].as_str().map(str::to_owned))
        .unwrap_or_default();
    format!("git commit -m '{}'", message.replace('\'', "'\\''"))
}

/// The command line a `worktree` call stands for.
fn worktree_command(args: &str) -> String {
    let args = serde_json::from_str::<serde_json::Value>(args).unwrap_or_default();
    let word = |key: &str, or: &str| {
        let text = args[key].as_str().unwrap_or(or);
        format!("'{}'", text.replace('\'', "'\\''"))
    };
    format!(
        "git worktree add -b {} {} {}",
        word("branch", ""),
        word("path", ""),
        word("base", "HEAD")
    )
}

/// The command line a `push` call stands for (#858).
fn push_command(call: &Call) -> String {
    if let Some(push) = call.commit.as_deref().and_then(|p| p.push.as_ref()) {
        return format!(
            "git push {} refs/heads/{}:refs/heads/{}",
            push.remote, push.branch, push.branch
        );
    }
    let args = serde_json::from_str::<serde_json::Value>(&call.args).unwrap_or_default();
    let remote = args["remote"].as_str().unwrap_or("");
    let branch = args["branch"].as_str().unwrap_or("");
    format!("git push {remote} refs/heads/{branch}:refs/heads/{branch}")
}

/// The command line a `forward` call stands for (#1313).
fn forward_command(args: &str) -> String {
    let args = serde_json::from_str::<serde_json::Value>(args).unwrap_or_default();
    let to = args["to"].as_str().unwrap_or("");
    format!("git merge --ff-only '{}'", to.replace('\'', "'\\''"))
}

/// The native `read` post-tool event, fed through `Binding::native()` so
/// both built-in hosts share the same `file_read_text` rule (#1591): a text
/// reply carries `type = "text"` and records as `file.read`; any other reply
/// is a plain tool call keeping its path.
pub fn native_read_event(
    policy: &CorePolicy,
    agent: u32,
    call: &Call,
    outcome: &Outcome,
) -> serde_json::Map<String, serde_json::Value> {
    let mut raw = serde_json::Map::new();
    raw.insert("session_id".into(), policy.session.clone().into());
    raw.insert(
        "cwd".into(),
        policy.cwd_of(agent).display().to_string().into(),
    );
    if agent != 0 {
        raw.insert("agent_id".into(), policy.names.actor_of(agent).into());
        raw.insert("agent_type".into(), "worker".into());
    }
    raw.insert("tool_name".into(), call.tool.clone().into());
    raw.insert(
        "tool_input".into(),
        serde_json::json!({ "subject": call.subject }),
    );
    let reply_type = if witnesses(outcome) { "text" } else { "other" };
    let mut response = serde_json::json!({ "type": reply_type });
    if let (Some(l), Some(obj)) = (outcome.receipt.lines, response.as_object_mut()) {
        obj.insert(
            "lines".into(),
            serde_json::json!({ "first": l.first, "returned": l.returned, "total": l.total }),
        );
    }
    raw.insert("tool_response".into(), response);
    raw
}

/// The event for `call` by `agent`, with the lines a read returned.
pub fn of(policy: &CorePolicy, agent: u32, call: &Call, outcome: Option<&Outcome>) -> SiteEvent {
    let searched = call.tool == "search";
    let composed = call.tool == "compose";
    if call.kind == Kind::Read
        && !searched
        && !composed
        && let Some(done) = outcome
    {
        let raw = native_read_event(policy, agent, call, done);
        let mut event = Binding::native().read_result(&raw, VIA);
        event.event = "post-tool";
        event.call = Some(call.id.0.to_string());
        // A failed read (missing file, error) was not a look.
        if done.status != Status::Ok {
            event.looked = false;
        }
        return event;
    }
    let mut kind = if composed {
        EventKind::Tool
    } else {
        EventKind::parse(call.kind.event_kind()).unwrap_or(EventKind::Tool)
    };
    // A search is never a read of any file (`native::receipt::search_saw`).
    if kind == EventKind::FileRead
        && outcome.is_some()
        && searched
        && !search_saw(Found::Partial, true, false)
    {
        kind = EventKind::Tool;
    }
    // A skill call that did not succeed is no load (#723).
    if kind == EventKind::Skill && outcome.is_some_and(|done| done.status != Status::Ok) {
        kind = EventKind::Tool;
    }
    let mut event = SiteEvent::new(kind, VIA);
    if outcome.is_some() {
        event.event = "post-tool";
    }
    event.tool = call.tool.clone();
    event.subject = Some(match call.kind {
        Kind::Kb => kb_command(&call.subject),
        // A rule or a route for `git commit` judges the tool unchanged
        // (#853), and the delivery guard reads the message as the body.
        Kind::Commit => commit_command(&call.args),
        // So does a rule for `git worktree add` (#1294).
        Kind::Worktree => worktree_command(&call.args),
        Kind::Push => push_command(call),
        Kind::Forward => forward_command(&call.args),
        // A guard rule on reads judges the root a search looks under.
        _ if searched => (serde_json::from_str::<serde_json::Value>(&call.args).ok())
            .and_then(|args| args["path"].as_str().map(str::to_owned))
            .unwrap_or_else(|| ".".to_owned()),
        // `git:REV:PATH` is judged at pre-tool as a read of the work-tree path (#1743).
        Kind::Read => match crate::read_address::resolve(&call.subject) {
            Ok(crate::read_address::Address::Git { path, .. }) => {
                if path.is_empty() {
                    ".".to_owned()
                } else {
                    path
                }
            }
            _ => call.subject.clone(),
        },
        _ => call.subject.clone(),
    });
    event.session = Some(policy.session.clone());
    event.call = Some(call.id.0.to_string());
    event.cwd = Some(policy.cwd_of(agent).display().to_string());
    if agent != 0 {
        event.actor = policy.names.actor_of(agent);
        event.actor_type = Some("worker".to_owned());
    }
    event.lines = outcome.and_then(|done| done.receipt.lines);
    if kind == EventKind::Shell {
        event.exit = outcome.and_then(|done| shell_exit(call, done));
    }
    event
}

/// Recorded exit code of a completed shell-like tool call (#1635): reads
/// `Did::Exit(code)` from `outcome.did` when present; for `kb` calls without
/// a `Did::Exit`, maps `Status::Ok` to `Some(0)`.
fn shell_exit(call: &Call, done: &Outcome) -> Option<i32> {
    if let Some(code) = done.did.iter().find_map(|did| match did {
        Did::Exit(code) => *code,
        _ => None,
    }) {
        return Some(code);
    }
    if call.kind == Kind::Kb {
        return Some(if done.status == Status::Ok { 0 } else { 1 });
    }
    None
}

/// The ledger line for a returned call, stamped with what every scoped stop
/// rule says of it, as the hook's line is (#754), and carrying search hits
/// and truncation status for similar-places verification (#1884).
pub fn ledger_line(
    policy: &CorePolicy,
    agent: u32,
    event: &SiteEvent,
    skill: Option<String>,
    outcome: Option<&Outcome>,
) -> serde_json::Value {
    let (cwd, now) = (policy.cwd_of(agent), policy.now());
    let (hits, cut) = match outcome.filter(|_| event.tool == "search") {
        Some(done) => (
            writfold_kb::guard::similar::extract_search_hits(&done.text),
            !matches!(done.receipt.coverage, Coverage::Whole),
        ),
        None => (Vec::new(), false),
    };
    let mut line =
        writfold_kb::guard::ledger::line_with_search(event, (now, VIA, &cwd), skill, &hits, cut);
    writfold_kb::guard::stop_scope::stamp(&policy.ws, &mut line, event, (&cwd, now));
    line
}

/// The digest a skill load returned, as the ledger line carries it
/// (`sha256:<hex>`): read from the `# skill=<id> digest=<hex>` line the
/// skill tool ends its text with (`tools::skill::Skill::outcome`). `None`
/// for anything that is not a successful skill load.
pub fn skill_digest(call: &Call, outcome: Option<&Outcome>) -> Option<String> {
    let done = outcome.filter(|d| call.kind == Kind::Skill && d.status == Status::Ok)?;
    let mark = format!("# skill={} digest=", call.subject.trim());
    let from = done.text.rfind(&mark)? + mark.len();
    let hex: String = (done.text.get(from..)?)
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    (!hex.is_empty()).then(|| format!("sha256:{hex}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_a_rule_reads_is_quoted_whole() {
        let line = commit_command(r#"{"message":"it's $(rm x)\n\ntwo"}"#);
        assert_eq!(line, "git commit -m 'it'\\''s $(rm x)\n\ntwo'");
    }
}
