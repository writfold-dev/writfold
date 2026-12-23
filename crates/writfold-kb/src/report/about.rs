//! What a report can be about: the names the binary declares.

/// The harness's tools.
const TOOLS: [&str; 14] = [
    "ask", "commit", "create", "deliver", "edit", "gate", "kb", "mail", "plan", "read", "run",
    "search", "skill", "spawn",
];

/// Where a guard judges.
const SITES: [&str; 6] = [
    "post-tool",
    "pre-compact",
    "pre-tool",
    "publish",
    "session-start",
    "stop",
];

/// The `kb` verbs a report names as `kb <verb>`.
const VERBS: [&str; 34] = [
    "agent",
    "brief",
    "catalog",
    "check",
    "checker",
    "checkpoint",
    "cite",
    "context",
    "deliver",
    "delta",
    "export",
    "find",
    "gate",
    "guard",
    "handoff",
    "hook",
    "impact",
    "index",
    "init",
    "lint",
    "observe",
    "path",
    "plan",
    "policy",
    "proposals",
    "propose",
    "record",
    "report",
    "reports",
    "resume",
    "runs",
    "stale",
    "status",
    "vocab",
];

/// The name stored for `about`: itself when Writfold declares it, else
/// `other`, with the name for the title.
pub(super) fn resolve(about: &str) -> (String, Option<&str>) {
    let verb = about.strip_prefix("kb ");
    let declared = TOOLS.contains(&about)
        || SITES.contains(&about)
        || ["harness", "docs", "other"].contains(&about)
        || verb.is_some_and(|v| VERBS.contains(&v));
    match declared {
        true => (about.to_owned(), None),
        false => ("other".to_owned(), Some(about)),
    }
}
