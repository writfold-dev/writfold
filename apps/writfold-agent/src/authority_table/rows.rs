//! One row per kind of call.
use super::admission::{Place, Then};
use writfold_core::native::commit::Place as Committed;
use writfold_harness::event::{NewTree, PlannedCommit, Wanted, WorkPlace};
use writfold_harness::question::Question;
use writfold_harness::tool::Kind;

pub(super) struct Row {
    pub name: &'static str,
    pub wanted: Wanted,
    /// What the tool itself decides once the engine let the call through.
    pub then: Then,
    /// The project's `[outside] never` names the command.
    pub never: bool,
}

fn row(name: &'static str, tool: &str, kind: Kind, subject: &str, args: String) -> Row {
    let wanted = Wanted {
        net: false,
        shows: Vec::new(),
        commit: None,
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args,
    };
    Row {
        name,
        wanted,
        then: Then::Nothing,
        never: false,
    }
}

fn run(place: &Place, name: &'static str, line: &str, more: serde_json::Value) -> Row {
    let args = more.to_string();
    let mut row = row(name, "run", Kind::Shell, line, args);
    row.wanted.shows = place.shows(&row.wanted.args);
    row.then = Then::Run;
    row
}

fn runs(place: &Place) -> Vec<Row> {
    let why = "a test";
    let beyond = place.beyond.display().to_string();
    let sign_in = place.home.join(".ssh").display().to_string();
    let plain = |name, line, more| run(place, name, line, more);
    let mut never = plain(
        "run under a project's never",
        "cargo publish",
        serde_json::json!({"outside": true, "why": why}),
    );
    never.never = true;
    vec![
        plain("run plain", "cargo test", serde_json::json!({})),
        plain(
            "run with write",
            "cargo fmt",
            serde_json::json!({"write": true}),
        ),
        plain(
            "run with network",
            "curl example.org",
            serde_json::json!({"network": true, "why": why}),
        ),
        plain(
            "run reading a folder",
            "ls",
            serde_json::json!({"read": [beyond.clone()], "why": why}),
        ),
        plain(
            "run reading a sign-in folder",
            "ls",
            serde_json::json!({"read": [sign_in], "why": why}),
        ),
        plain(
            "run writing a folder",
            "touch x",
            serde_json::json!({"write": [beyond], "why": why}),
        ),
        plain(
            "run outside",
            "docker ps",
            serde_json::json!({"outside": true, "why": why}),
        ),
        plain("git push typed into run", "git push", serde_json::json!({})),
        never,
    ]
}

fn web() -> Vec<Row> {
    let fetch = |name, url| row(name, "web", Kind::Web, url, "{}".into());
    vec![
        fetch("web, a listed origin", "https://listed.example/page"),
        fetch("web, an origin on no list", "https://other.example/page"),
        fetch(
            "web, an origin the project leaves out",
            "https://left.example/page",
        ),
    ]
}

fn kb() -> Vec<Row> {
    let line = |name, subject: &str| row(name, "kb", Kind::Kb, subject, String::new());
    let gate = |name, declared, network| {
        let mut row = line(name, "gate run unit");
        row.wanted.net = network;
        row.then = Then::Gate { declared, network };
        row
    };
    vec![
        line("kb reading", "status"),
        line("kb plan", "plan show"),
        gate("kb gate run, outputs declared", true, false),
        gate("kb gate run, no outputs", false, false),
        gate("kb gate run, declares the network", true, true),
    ]
}

fn files(place: &Place) -> Vec<Row> {
    let beyond = place.beyond.join("there").display().to_string();
    let edit = |name, path: &str, args: serde_json::Value| {
        let mut row = row(name, "edit", Kind::Write, path, args.to_string());
        row.then = Then::Edit;
        row
    };
    let change = serde_json::json!({"before": "one", "after": "two"});
    let read = |name, path: &str| {
        let mut row = row(name, "read", Kind::Read, path, String::new());
        row.then = Then::Read;
        row
    };
    let sign_in = place.home.join(".ssh/key").display().to_string();
    let mut search = row(
        "search beyond the tree",
        "search",
        Kind::Read,
        "one",
        "{\"path\":\"..\"}".into(),
    );
    search.then = Then::Search;
    vec![
        edit("edit in the tree", "a.txt", change.clone()),
        edit("edit of a reserved place", ".git/config", change.clone()),
        edit("edit beyond the tree", &beyond, change),
        edit(
            "create beyond the tree",
            &format!("{beyond}-new"),
            serde_json::json!({"create": "x"}),
        ),
        read("read in the tree", "a.txt"),
        read("read beyond the tree", &beyond),
        read("read in a sign-in place", &sign_in),
        search,
    ]
}

fn question() -> String {
    let option = |label: &str| (label.to_owned(), format!("the {label} one"));
    let question = Question {
        text: "which one?".into(),
        many: false,
        typed: false,
        grant: false,
        options: vec![option("first"), option("second")],
    };
    question.encode()
}

/// A `worktree` call as the host plans one that could be made.
fn new_worktree() -> PlannedCommit {
    PlannedCommit {
        folder: None,
        branch: Some("topic".into()),
        fresh: None,
        parent: Some("4f2a91c0".into()),
        places: Vec::new(),
        files: Vec::new(),
        hooks: Vec::new(),
        barred: None,
        made: Some(NewTree {
            repository: "/r/repo".into(),
            path: "/r/repo-topic".into(),
            base: "HEAD".into(),
            place: WorkPlace {
                holds_home: false,
                holds_tree: false,
                sign_in: false,
                tool_root: false,
                reserved: false,
                unlooked: false,
            },
        }),
    }
}

fn others() -> Vec<Row> {
    let spawn = |name, args: &str| row(name, "spawn", Kind::Spawn, "scout", args.into());
    let mut commit = row(
        "commit",
        "commit",
        Kind::Commit,
        "a change",
        "{\"message\":\"a change\"}".into(),
    );
    commit.wanted.commit = Some(Box::new(PlannedCommit {
        folder: None,
        branch: Some("work".into()),
        fresh: None,
        parent: Some("4f2a91c0".into()),
        places: vec![Committed::Inside],
        files: vec![("a.txt".into(), "+1 -0".into())],
        hooks: Vec::new(),
        barred: None,
        made: None,
    }));
    let mut worktree = row(
        "worktree",
        "worktree",
        Kind::Worktree,
        "../repo-topic",
        "{\"branch\":\"topic\",\"path\":\"../repo-topic\"}".into(),
    );
    worktree.wanted.commit = Some(Box::new(new_worktree()));
    let one = |name, tool, kind, subject| row(name, tool, kind, subject, String::new());
    vec![
        spawn(
            "spawn, a listed model",
            r#"{"task":"look","model":"small"}"#,
        ),
        spawn(
            "spawn, a model on no list",
            r#"{"task":"look","model":"huge"}"#,
        ),
        spawn("spawn, no model named", r#"{"task":"look"}"#),
        commit,
        worktree,
        one("deliver", "deliver", Kind::Deliver, "c1"),
        one("publish", "publish", Kind::Publish, "c1"),
        one("report", "report", Kind::Report, "a fault"),
        one("skill", "skill", Kind::Skill, "a-skill"),
        one("adopt", "adopt", Kind::Write, "scout"),
        one("mail", "send", Kind::Mail, "scout"),
        row("ask", "ask", Kind::Ask, "which one?", question()),
    ]
}

/// The spawn that makes the child of the `a child` lines.
pub(super) fn plain_spawn() -> Wanted {
    row(
        "",
        "spawn",
        Kind::Spawn,
        "child",
        r#"{"task":"look"}"#.into(),
    )
    .wanted
}

pub(super) fn rows(place: &Place) -> Vec<Row> {
    let mut all = runs(place);
    all.extend(web());
    all.extend(kb());
    all.extend(files(place));
    all.extend(others());
    all
}
