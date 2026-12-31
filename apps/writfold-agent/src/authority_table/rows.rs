//! One row per kind of call.
mod git;
mod kept;

use super::admission::{Place, Then};
use writfold_core::native::authority::Act;
use writfold_core::native::commit::Place as Committed;
use writfold_harness::event::{Named, NewTree, PlannedCommit, Recorded, Wanted, WorkPlace};
use writfold_harness::profile::{Profile, all_acts};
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
    let named = Named {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args,
    };
    let wanted = Wanted::recorded(named, Recorded::default());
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

/// A command a project says never runs outside, however the line runs it
/// (#1355).
fn wrapped_never(place: &Place) -> [Row; 3] {
    [
        ("a never command through a shell", "sh -c \"cargo publish\""),
        (
            "a never command after an assignment",
            "env X=1 cargo publish",
        ),
        ("a command that cannot be read", "$tool publish"),
    ]
    .map(|(name, line)| {
        let mut row = run(place, name, line, serde_json::json!({}));
        row.never = true;
        row
    })
}

fn runs(place: &Place) -> Vec<Row> {
    let why = "a test";
    let beyond = place.beyond.display().to_string();
    let sign_in = place.home.join(".ssh").display().to_string();
    let another = place.beyond.join(".git").display().to_string();
    let own = place.home.join(".config/writfold").display().to_string();
    let config = place.home.join(".config").display().to_string();
    let plain = |name, line, more| run(place, name, line, more);
    let mut never = plain(
        "run under a project's never",
        "cargo publish",
        serde_json::json!({"outside": true, "why": why}),
    );
    never.never = true;
    let mut listed = plain(
        "a never command run plain",
        "cargo publish",
        serde_json::json!({}),
    );
    listed.never = true;
    let mut rows = vec![
        listed,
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
        plain(
            "run reading another repository's .git",
            "ls",
            serde_json::json!({"read": [another], "why": why}),
        ),
        plain(
            "run writing your writfold folder",
            "touch x",
            serde_json::json!({"write": [own], "why": why}),
        ),
        plain(
            "run writing the folder above your writfold folder",
            "touch x",
            serde_json::json!({"write": [config], "why": why}),
        ),
        plain("git push typed into run", "git push", serde_json::json!({})),
        never,
    ];
    rows.splice(1..1, wrapped_never(place));
    rows
}

fn web() -> Vec<Row> {
    let fetch = |name, url| row(name, "web", Kind::Web, url, "{}".into());
    vec![
        fetch("web, a listed origin", "https://listed.example/page"),
        fetch("web, an origin on no list", "https://other.example/page"),
        fetch(
            "web, an address of this machine on no list",
            "http://127.0.0.1:8000/page",
        ),
        fetch(
            "web, a listed address of this machine",
            "http://127.0.0.2:8000/page",
        ),
        fetch(
            "web, a listed name of a private address",
            "https://intra.example/page",
        ),
        fetch(
            "web, a listed link-local address",
            "http://169.254.169.254/latest",
        ),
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
        line("kb stale", "stale"),
        line("kb check", "check"),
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
    let attached = |name, path: &str| {
        let mut row = read(name, path);
        row.then = Then::Attached;
        row
    };
    let mut search = row(
        "search beyond the tree",
        "search",
        Kind::Read,
        "one",
        "{\"path\":\"..\"}".into(),
    );
    search.then = Then::Search;
    // What the box of a path beyond the tree would name: its folder.
    let shown = |mut row: Row, key: &str, folder: &std::path::Path| {
        let asked = serde_json::json!({ key: [folder.display().to_string()] });
        row.wanted.shows = place.shows(&asked.to_string());
        row
    };
    let new = serde_json::json!({"create": "x"});
    vec![
        edit("edit in the tree", "a.txt", change.clone()),
        edit("edit of a reserved place", ".git/config", change.clone()),
        shown(
            edit("edit beyond the tree", &beyond, change),
            "write",
            &place.beyond,
        ),
        shown(
            edit("create beyond the tree", &format!("{beyond}-new"), new),
            "write",
            &place.beyond,
        ),
        read("read in the tree", "a.txt"),
        attached("attached read in the tree", "a.txt"),
        shown(
            attached("attached read beyond the tree", &beyond),
            "read",
            &place.beyond,
        ),
        shown(read("read beyond the tree", &beyond), "read", &place.beyond),
        shown(
            read("read in a sign-in place", &sign_in),
            "read",
            &place.home.join(".ssh"),
        ),
        shown(search, "read", &place.root),
        work(place),
    ]
}

/// A read in a folder the session shows: a work folder beyond the tree.
fn work(place: &Place) -> Row {
    let file = place.beyond.join("there").display().to_string();
    let mut shown = row(
        "read in a work folder",
        "read",
        Kind::Read,
        &file,
        String::new(),
    );
    shown.then = Then::Shown;
    shown
}

fn question() -> String {
    let option = |label: &str| (label.to_owned(), format!("the {label} one"));
    let question = Question {
        text: "which one?".into(),
        many: false,
        typed: false,
        grant: false,
        claim: false,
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
        push: None,
        forward: None,
        proposal: None,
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
        push: None,
        forward: None,
        proposal: None,
    }));
    let mut worktree = row(
        "worktree",
        "worktree",
        Kind::Worktree,
        "../repo-topic",
        "{\"branch\":\"topic\",\"path\":\"../repo-topic\"}".into(),
    );
    worktree.wanted.commit = Some(Box::new(new_worktree()));
    let [push, forward, merge] = git::rows();
    let one = |name, tool, kind, subject| row(name, tool, kind, subject, String::new());
    let mut out: Vec<Row> = [
        ("spawn, a listed model", r#"{"task":"look","model":"small"}"#),
        ("spawn, a model on no list", r#"{"task":"look","model":"huge"}"#),
        ("spawn, no model named", r#"{"task":"look"}"#),
        ("spawn, a model of another provider", r#"{"task":"look","model":"two/far"}"#),
        ("spawn, with a bound", r#"{"task":"fix","write":true,"bound":true,"requests":10,"max_calls":10}"#),
        ("spawn, plan step bound", r#"{"task":"implement","step":"implement","tools":["read","edit","run"],"write":true,"max_calls":10}"#),
    ]
    .into_iter()
    .map(|(n, a)| spawn(n, a))
    .collect();
    out.extend([
        commit,
        worktree,
        push,
        forward,
        merge,
        one("deliver", "deliver", Kind::Deliver, "c1"),
        one("publish", "publish", Kind::Publish, "c1"),
        one("report", "report", Kind::Report, "a fault"),
        one("skill", "skill", Kind::Skill, "a-skill"),
        one("adopt", "adopt", Kind::Write, "scout"),
        one("mail", "send", Kind::Mail, "scout"),
        row("ask", "ask", Kind::Ask, "which one?", question()),
        row(
            "compose",
            "compose",
            Kind::Read,
            "10 looks",
            r#"{"script":"1 + 1","looks":10}"#.into(),
        ),
    ]);
    out
}

/// The spawn that makes the child of the `a child` lines.
pub(super) fn plain_spawn() -> Wanted {
    let args = r#"{"task":"look"}"#;
    row("", "spawn", Kind::Spawn, "child", args.into()).wanted
}

/// The spawn that makes the child of the `writing child` lines: it holds
/// write and the network.
pub(super) fn writing_spawn() -> Wanted {
    let args = r#"{"task":"fix","write":true}"#;
    row("", "spawn", Kind::Spawn, "fixer", args.into()).wanted
}

/// A child of a profile that asks for every right, or every right but the
/// network, and may ask the operator for the same: the profile and its
/// spawn.
pub(super) fn profiled(network: bool) -> (Profile, Wanted) {
    let mut all = all_acts();
    if !network {
        all.retain(|act| !matches!(act, Act::Reach | Act::Fetch));
    }
    let profile = Profile {
        id: "hand".into(),
        asks: all.clone(),
        fuel: None,
        own: false,
        model: None,
        effort: None,
        askable: Some(all),
        rows: Default::default(),
    };
    let args = r#"{"task":"fix"}"#;
    let spawn = row("", "spawn", Kind::Spawn, "hand", args.into()).wanted;
    (profile, spawn)
}

pub(super) fn rows(place: &Place) -> Vec<Row> {
    let mut all = runs(place);
    all.extend(web());
    all.extend(kb());
    all.extend(files(place));
    all.extend(kept::files(place));
    all.extend(others());
    all.push(row(
        "task read",
        "task",
        Kind::Shell,
        "task",
        r#"{"id":1,"do":"read"}"#.into(),
    ));
    all
}
