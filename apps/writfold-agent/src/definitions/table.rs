//! Canonical table of the 16 model-visible tool definitions (#1742,
//! RFC `docs/rfcs/2026-12-26-the-surface-a-model-sees.md`).
//!
//! Each row names one tool, one form of its arguments, the calculus
//! operation(s) it asks for, the cells it touches, the bound for any
//! multi-operation form, the `Act` set its `effects()` may declare, and the
//! operator-facing summary printed by `/tools`.
use writfold_harness::wants::Act;

/// One row of the definitions table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DefinitionRow {
    pub tool: &'static str,
    pub form: &'static str,
    pub operation: &'static str,
    pub cells: &'static str,
    /// Required whenever a form asks for more than one operation.
    pub bound: Option<&'static str>,
    /// Allowed `Act` values returned by `Tool::effects()`.
    pub acts: &'static [Act],
    /// Human-readable summary line printed by `/tools` (from the first row of each tool).
    pub summary: &'static str,
}

/// All 16 model-visible tools and their present forms.
pub const TABLE: &[DefinitionRow] = &[
    // 1. read
    DefinitionRow {
        tool: "read",
        form: "path in tree or beyond",
        operation: "look",
        cells: "files",
        bound: None,
        acts: &[Act::Read],
        summary: "reads files or saved session output; never writes or runs a program",
    },
    DefinitionRow {
        tool: "read",
        form: "kept session output (agent:N / output)",
        operation: "look",
        cells: "session output",
        bound: None,
        acts: &[Act::Read],
        summary: "reads files or saved session output; never writes or runs a program",
    },
    // 2. search
    DefinitionRow {
        tool: "search",
        form: "text or path glob under path",
        operation: "look",
        cells: "files",
        bound: None,
        acts: &[Act::Read],
        summary: "searches files in the tree or an allowed folder; read-only",
    },
    // 3. web
    DefinitionRow {
        tool: "web",
        form: "http/https URL",
        operation: "tell",
        cells: "external origin",
        bound: Some("at most 5 redirects to other origins; one GET request per hop"),
        acts: &[Act::Fetch],
        summary: "fetches one web address over the network; read-only",
    },
    // 4. skill
    DefinitionRow {
        tool: "skill",
        form: "declared skill id",
        operation: "look",
        cells: "declared skills",
        bound: None,
        acts: &[Act::Read],
        summary: "loads one declared skill from the project or operator catalog",
    },
    // 5. edit
    DefinitionRow {
        tool: "edit",
        form: "replace, create, write, delete, move, or multi-file changes",
        operation: "change",
        cells: "files",
        bound: None,
        acts: &[Act::Write, Act::Read],
        summary: "changes files it names; never runs a program; never leaves the machine",
    },
    // 6. commit
    DefinitionRow {
        tool: "commit",
        form: "named paths, optional branch",
        operation: "look + change",
        cells: "files, refs",
        bound: Some("one commit on named paths; never pushes"),
        acts: &[Act::Commit],
        summary: "inspects named paths and creates one local Git commit; never pushes",
    },
    // 7. worktree
    DefinitionRow {
        tool: "worktree",
        form: "create worktree at path, or remove clean linked worktree (`remove: true`)",
        operation: "change",
        cells: "refs, tree",
        bound: None,
        acts: &[Act::Write],
        summary: "creates one local Git worktree on a branch, or removes a clean linked worktree",
    },
    // 7b. push (#858)
    DefinitionRow {
        tool: "push",
        form: "branch, optional remote",
        operation: "emit",
        cells: "remote refs",
        bound: None,
        acts: &[Act::Push],
        summary: "pushes one local branch to one remote without force or hooks; leaves the machine",
    },
    // 7c. forward (#1313)
    DefinitionRow {
        tool: "forward",
        form: "fast-forward checked-out branch to local commit",
        operation: "look + change",
        cells: "refs, tree",
        bound: Some(
            "one fast-forward of a checked-out branch to a local commit; never fetches or rewrites history",
        ),
        acts: &[Act::Commit],
        summary: "fast-forwards the checked-out branch in the work tree or a work folder to a local commit; no hooks",
    },
    // 7d. merge (#1738)
    DefinitionRow {
        tool: "merge",
        form: "forward, clean merge (commit-tree + update-ref), or adopt child",
        operation: "look + change",
        cells: "refs, tree, files",
        bound: Some(
            "one local fast-forward, conflict-free merge commit, or child adopt; never fetches or rewrites history",
        ),
        acts: &[Act::Commit],
        summary: "fast-forwards, cleanly merges (commit-tree + update-ref), or adopts a child's work; no hooks",
    },
    // 8. adopt
    DefinitionRow {
        tool: "adopt",
        form: "child worktree changes",
        operation: "change",
        cells: "files",
        bound: None,
        acts: &[Act::Write],
        summary: "adopts a finished child agent's changes into the parent work tree",
    },
    // 9. run
    DefinitionRow {
        tool: "run",
        form: "sandboxed command (optional write/network/folders)",
        operation: "exec",
        cells: "process, tree",
        bound: Some(
            "one supervised process group with timeout; optional write, network, or shown folders",
        ),
        acts: &[
            Act::Run,
            Act::Write,
            Act::Read,
            Act::Reach,
            Act::Commit,
            Act::Publish,
            Act::Push,
        ],
        summary: "runs one command in the sandbox (or outside when approved); may write or reach network if declared",
    },
    DefinitionRow {
        tool: "run",
        form: "command with outside=true",
        operation: "exec",
        cells: "process outside sandbox",
        bound: Some("one supervised process group without sandbox; requires operator approval"),
        acts: &[
            Act::Run,
            Act::Write,
            Act::Read,
            Act::Reach,
            Act::Commit,
            Act::Publish,
            Act::Push,
        ],
        summary: "runs one command in the sandbox (or outside when approved); may write or reach network if declared",
    },
    // 10. kb
    DefinitionRow {
        tool: "kb",
        form: "read-only KB verb",
        operation: "look",
        cells: "KB records",
        bound: None,
        acts: &[Act::Read],
        summary: "reads or updates KB records and runs declared gates or staleness checks",
    },
    DefinitionRow {
        tool: "kb",
        form: "write/record/checkpoint/plan verb",
        operation: "change",
        cells: "KB records",
        bound: None,
        acts: &[Act::Kb],
        summary: "reads or updates KB records and runs declared gates or staleness checks",
    },
    DefinitionRow {
        tool: "kb",
        form: "gate run / verify",
        operation: "judge + exec",
        cells: "KB records, gate process",
        bound: Some("one declared gate command with timeout and optional network"),
        acts: &[Act::Gate, Act::Reach, Act::Run],
        summary: "reads or updates KB records and runs declared gates or staleness checks",
    },
    DefinitionRow {
        tool: "kb",
        form: "stale / check with external checkers",
        operation: "look + exec",
        cells: "KB records, checker processes",
        bound: Some("read KB plus declared checkers with optional network"),
        acts: &[Act::Read, Act::Kb, Act::Run, Act::Reach],
        summary: "reads or updates KB records and runs declared gates or staleness checks",
    },
    // 11. deliver
    DefinitionRow {
        tool: "deliver",
        form: "check existing delivery candidate",
        operation: "judge",
        cells: "KB records, candidate",
        bound: None,
        acts: &[Act::Deliver],
        summary: "checks a delivery candidate against its mode and gates; never publishes",
    },
    // 12. publish
    DefinitionRow {
        tool: "publish",
        form: "publish verified route",
        operation: "emit",
        cells: "external destination",
        bound: None,
        acts: &[Act::Publish],
        summary: "emits a verified delivery to an external route when approved",
    },
    // 13. report
    DefinitionRow {
        tool: "report",
        form: "draft local bug/friction report",
        operation: "change",
        cells: "local draft record",
        bound: None,
        acts: &[Act::Report],
        summary: "records a local bug or friction draft; never posts without approval",
    },
    // 14. spawn
    DefinitionRow {
        tool: "spawn",
        form: "start child agent (optional worktree)",
        operation: "spawn + change",
        cells: "worker, optional tree",
        bound: Some("one child agent within parent fuel and standing bounds"),
        acts: &[],
        summary: "starts a bounded child agent (engine-hosted); inherits standing ceiling",
    },
    // 15. mail
    DefinitionRow {
        tool: "mail",
        form: "message to child or parent",
        operation: "tell",
        cells: "worker mailbox",
        bound: None,
        acts: &[],
        summary: "sends a message to a child or parent agent (engine-hosted)",
    },
    // 16. ask
    DefinitionRow {
        tool: "ask",
        form: "question for operator",
        operation: "ask",
        cells: "operator",
        bound: None,
        acts: &[],
        summary: "asks the operator a question and waits for their answer (engine-hosted)",
    },
    // 17. wait (#1839)
    DefinitionRow {
        tool: "wait",
        form: "wait on owned child handles or timer",
        operation: "look",
        cells: "worker handles",
        bound: None,
        acts: &[],
        summary: "waits for owned child turns to end, a timer to expire, or mail to arrive (engine-hosted)",
    },
    // 18. stop (#1839)
    DefinitionRow {
        tool: "stop",
        form: "stop and close an owned child agent",
        operation: "change",
        cells: "worker",
        bound: None,
        acts: &[],
        summary: "stops and closes an owned child agent (engine-hosted)",
    },
    // 19. hand_over (#1840)
    DefinitionRow {
        tool: "hand_over",
        form: "hand a live child turn to session or owner",
        operation: "change",
        cells: "worker ownership",
        bound: None,
        acts: &[],
        summary: "hands a live child turn and its request reservation to the session or parent owner (engine-hosted)",
    },
    // 20. task (#989; offered only when `[tasks] on = true`)
    DefinitionRow {
        tool: "task",
        form: "read, wait for, or stop a background task",
        operation: "look + exec",
        cells: "background task output, process group",
        bound: Some("one background task by id; bounded read/wait or process-group stop"),
        acts: &[Act::Read],
        summary: "reads, waits for, or stops a background task started with `run`",
    },
    // 21. compose (#1863, #1864; List 3 only, looking script)
    DefinitionRow {
        tool: "compose",
        form: "Starlark looking script (read, search, read-only kb)",
        operation: "look",
        cells: "files, KB records",
        bound: Some("at most 200 looks (default 40), 4 MiB total answers, confined worker"),
        acts: &[Act::Read],
        summary: "runs a confined Starlark script that only looks and returns a value; changes nothing",
    },
];
