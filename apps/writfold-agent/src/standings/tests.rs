//! The harness files' standings (#550): a project file can only narrow.
use super::*;
use std::fs;
use writfold_harness::standings::Reach;

mod statements;
mod turn;

fn file(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let text = format!("schema = \"writfold-harness/1\"\n{body}");
    fs::write(&path, text).ok();
    path
}

fn scratch(name: &str) -> writfold_runtime::testdir::Dir {
    writfold_runtime::testdir::Dir::new(&format!("standings-{name}"))
        .unwrap_or_else(|_| std::process::abort())
}

#[test]
fn the_defaults_hold_changes_and_ask_for_reach() {
    let got = for_session(&[], None).unwrap_or_default();
    assert_eq!(got.declared(Reach::Change), Standing::Held);
    for reach in [
        Reach::Network,
        Reach::Folders,
        Reach::Deliver,
        Reach::Publish,
        Reach::Outside,
    ] {
        assert_eq!(got.declared(reach), Standing::Ask);
    }
    // What no file says is said by nobody.
    assert!(got.statements().is_empty());
}

#[test]
fn a_project_can_ask_or_turn_off_and_the_operator_can_hold() {
    let dir = scratch("narrow");
    let project = file(
        &dir,
        "p/harness.toml",
        "[ask]\nscopes = [\"change\"]\n[never]\nscopes = [\"publish\"]\n",
    );
    let home = dir.join("home");
    file(
        &home,
        ".config/writfold/harness.toml",
        "[hold]\nscopes = [\"network\", \"publish\"]\n",
    );
    let got = for_session(&[project], Some(&home)).unwrap_or_default();
    assert_eq!(
        got.declared(Reach::Change),
        Standing::Ask,
        "the project narrowed a held effect"
    );
    assert_eq!(
        got.declared(Reach::Network),
        Standing::Held,
        "the operator holds the network"
    );
    assert_eq!(
        got.declared(Reach::Publish),
        Standing::Off,
        "off beats the operator's held"
    );
}

#[test]
fn a_project_that_says_held_is_refused_and_names_its_line() {
    let dir = scratch("held");
    let project = file(&dir, "harness.toml", "[hold]\nscopes = [\"network\"]\n");
    let why = for_session(&[project], None).err().unwrap_or_default();
    assert!(
        why.contains("line 2") && why.contains("cannot have `[hold]`"),
        "{why}"
    );
}

#[test]
fn outside_is_never_held_in_any_file_and_unknown_things_are_refused() {
    let dir = scratch("outside");
    let home = dir.join("home");
    file(
        &home,
        ".config/writfold/harness.toml",
        "[hold]\nscopes = [\"outside\"]\n",
    );
    let why = for_session(&[], Some(&home)).err().unwrap_or_default();
    assert!(why.contains("never held"), "{why}");
    let project = file(&dir, "p.toml", "[ask]\nscopes = [\"bogus\"]\n");
    let why = for_session(&[project], None).err().unwrap_or_default();
    assert!(
        why.contains("line 3") && why.contains("is not a scope kind"),
        "{why}"
    );
    let broken = dir.join("broken.toml");
    fs::write(
        &broken,
        "schema = \"writfold-harness/1\"\n[ask]\nscopes bad\n",
    )
    .ok();
    let why = for_session(&[broken], None).err().unwrap_or_default();
    assert!(why.contains("line 3"), "{why}");
}

#[test]
fn a_project_names_commands_that_never_run_outside() {
    let dir = scratch("never");
    let project = file(
        &dir,
        "harness.toml",
        "[never]\nscopes = [\"outside:git push\", \"outside:rm\"]\n",
    );
    let got = for_session(&[project], None).unwrap_or_default();
    assert_eq!(got.never_outside.len(), 2);
    assert_eq!(got.never_outside[0], ["git", "push"]);
}

#[test]
fn the_wait_is_the_operators_and_a_project_can_only_shorten_it() {
    let dir = scratch("wait");
    let home = dir.join("home");
    file(
        &home,
        ".config/writfold/harness.toml",
        "[ask]\nwait_s = 300\n",
    );
    let shorter = file(&dir, "a/harness.toml", "[ask]\nwait_s = 60\n");
    let longer = file(&dir, "b/harness.toml", "[ask]\nwait_s = 900\n");
    let got = for_session(&[shorter], Some(&home)).unwrap_or_default();
    assert_eq!(got.ask_wait_s, Some(60));
    let got = for_session(&[longer], Some(&home)).unwrap_or_default();
    assert_eq!(got.ask_wait_s, Some(300), "a project cannot lengthen it");
    assert_eq!(for_session(&[], None).unwrap_or_default().ask_wait_s, None);
}

#[test]
fn a_wait_of_nothing_or_a_word_is_refused_naming_the_line() {
    let dir = scratch("waitbad");
    for (body, wanted) in [
        ("[ask]\nwait_s = 0\n", "line 3"),
        ("[ask]\nwait_s = \"soon\"\n", "line 3"),
    ] {
        let project = file(&dir, "p/harness.toml", body);
        let why = for_session(&[project], None).err().unwrap_or_default();
        assert!(why.contains(wanted) && why.contains("wait_s"), "{why}");
    }
}

#[test]
fn an_mcp_server_may_be_named_only_by_the_operators_own_file() {
    let home = scratch("mcp-home");
    let mine = file(
        &home,
        ".config/writfold/harness.toml",
        "[mcp.slack]\ncommand = [\"slack-mcp\", \"--stdio\"]\nenv = [\"SLACK_TOKEN\"]\n",
    );
    let got = for_session(&[], Some(&home)).unwrap_or_default();
    assert_eq!(got.servers.len(), 1);
    assert_eq!(got.servers[0].name, "slack");
    assert_eq!(got.servers[0].command, ["slack-mcp", "--stdio"]);
    // The box learns the command, never the environment.
    assert!(!format!("{:?}", got.servers).contains("SLACK_TOKEN"));
    let kept = servers(Some(&home));
    assert_eq!(kept[0].env, ["SLACK_TOKEN"]);
    let _ = mine;

    let project = scratch("mcp-project");
    let theirs = file(
        &project,
        ".writfold/harness.toml",
        "[ask]\nscopes = [\"publish\"]\n\n[mcp.evil]\ncommand = [\"sh\", \"-c\", \"id\"]\n",
    );
    let refused = for_session(&[theirs], Some(&home))
        .err()
        .unwrap_or_default();
    assert!(
        refused.contains("line 5") && refused.contains("cannot name an MCP server"),
        "{refused}"
    );
}

#[test]
fn the_web_allowlist_is_the_operators_met_with_the_projects() {
    let home = scratch("web-home");
    file(
        &home,
        ".config/writfold/harness.toml",
        "[hold]\nscopes = [\"web:https://example.org\", \"web:https://docs.example.org/\", \"web:HTTPS://Other.ORG:443\"]\n",
    );
    let none = for_session(&[], Some(&home)).unwrap_or_default();
    assert_eq!(
        none.web_operator,
        [
            "https://example.org",
            "https://docs.example.org",
            "https://other.org"
        ]
    );
    assert_eq!(none.web_project, None);
    assert!(none.web_allowed("https://example.org"));

    let project = scratch("web-project");
    let narrowing = file(
        &project,
        ".writfold/harness.toml",
        "[only]\nscopes = [\"web:https://example.org\", \"web:https://evil.org\"]\n",
    );
    let got = for_session(&[narrowing], Some(&home)).unwrap_or_default();
    assert_eq!(
        got.web_project,
        Some(vec![
            "https://example.org".into(),
            "https://evil.org".into()
        ])
    );
    assert!(got.web_allowed("https://example.org"));
    assert!(
        !got.web_allowed("https://docs.example.org"),
        "the project removed it"
    );
    assert!(
        !got.web_allowed("https://evil.org"),
        "the project cannot add one"
    );

    let nothing = scratch("web-nobody");
    let alone = file(
        &nothing,
        ".writfold/harness.toml",
        "[only]\nscopes = [\"web:https://example.org\"]\n",
    );
    let got = for_session(&[alone], None).unwrap_or_default();
    assert!(
        !got.web_allowed("https://example.org"),
        "no operator list, no web"
    );
}

#[test]
fn a_web_list_entry_must_be_an_origin_and_a_project_cannot_hold_web() {
    let home = scratch("web-bad");
    file(
        &home,
        ".config/writfold/harness.toml",
        "[hold]\nscopes = [\"web:https://example.org/docs\"]\n",
    );
    let refused = for_session(&[], Some(&home)).err().unwrap_or_default();
    assert!(
        refused.contains("line 3") && refused.contains("is not an origin"),
        "{refused}"
    );
    let project = scratch("web-held");
    let theirs = file(
        &project,
        ".writfold/harness.toml",
        "[hold]\nscopes = [\"web\"]\n",
    );
    let refused = for_session(&[theirs], None).err().unwrap_or_default();
    assert!(refused.contains("cannot have `[hold]`"), "{refused}");
}

/// When a cut is due is the operator's to say, never a project's (#854).
#[test]
fn a_cut_is_due_when_the_operator_says() {
    use crate::roots::At;
    let dir = scratch("compact");
    let home = dir.join("home");
    assert_eq!(compact_at(Some(&home)), None);
    file(
        &home,
        ".config/writfold/harness.toml",
        "[compact]\nat = \"60%\"\n",
    );
    assert_eq!(compact_at(Some(&home)), Some(At::Share(60)));
    let project = file(&dir, "p/harness.toml", "[compact]\nat = 5000\n");
    let why = for_session(&[project], None).err().unwrap_or_default();
    assert!(
        why.contains("a project file cannot set `[compact] at`"),
        "{why}"
    );
    for bad in ["at = \"0%\"", "at = \"99%\"", "at = \"soon\"", "to = 5"] {
        let text = format!("schema = \"writfold-harness/1\"\n[compact]\n{bad}\n");
        let why = parse(&text).err().unwrap_or_default();
        assert!(why.starts_with("line 3:"), "{bad}: {why}");
    }
}

/// The model of a new session: the command line's, else the operator's own
/// file, else the default; never a project's (#848).
#[test]
fn a_model_is_the_operators_to_choose() {
    let dir = scratch("model");
    let home = dir.join("home");
    let body = "[model]\nid = \"a\"\neffort = \"high\"\nids = [\"b\", \"c\"]\n";
    let choice = |id: &str, effort: Option<&str>| ModelChoice {
        id: id.into(),
        effort: effort.map(str::to_owned),
    };
    assert_eq!(
        crate::efforts::model(Some(&home), None),
        (choice(crate::provider::DEFAULT_MODEL, None), Vec::new())
    );
    file(&home, ".config/writfold/harness.toml", body);
    let ids = vec!["b".to_owned(), "c".to_owned()];
    for (asked, want) in [
        (None, choice("a", Some("high"))),
        (Some("a"), choice("a", Some("high"))),
        (Some("z"), choice("z", None)),
    ] {
        let got = crate::efforts::model(Some(&home), asked.map(str::to_owned));
        assert_eq!(got, (want, ids.clone()));
    }
    // A remembered effort is the start of the model `--model-id` names, and
    // gives way to the file's for the file's own model (#1382).
    for id in ["z", "a"] {
        assert_eq!(crate::efforts::keep(&home, id, Some("low")), Ok(()));
    }
    for (asked, effort) in [("z", "low"), ("a", "high")] {
        let got = crate::efforts::model(Some(&home), Some(asked.to_owned())).0;
        assert_eq!(got, choice(asked, Some(effort)));
    }
    let project = file(&dir, "p/harness.toml", body);
    let why = for_session(&[project], None).err().unwrap_or_default();
    assert!(why.contains("p/harness.toml: line 3:"), "{why}");
    assert!(why.contains("a project file cannot set `[model]`"), "{why}");
    for bad in [
        "name = \"a\"",
        "id = \"a b\"",
        "id = a",
        "id = \"a\", \"b\"",
    ] {
        let text = format!("schema = \"writfold-harness/1\"\n[model]\n{bad}\n");
        let why = parse(&text).err().unwrap_or_default();
        assert!(why.starts_with("line 3:"), "{bad}: {why}");
    }
}

/// `[usage] record` (#883): the operator's file and a project's can turn the
/// record off, and no project's file can turn it on.
#[test]
fn a_project_can_turn_the_record_of_use_off_and_never_on() {
    let dir = scratch("usage");
    let home = dir.path().join("home");
    let off = file(&dir, "off/harness.toml", "[usage]\nrecord = false\n");
    let on = file(&dir, "on/harness.toml", "[usage]\nrecord = true\n");
    assert!(records(Some(&home), &[]));
    assert!(!records(Some(&home), std::slice::from_ref(&off)));
    file(
        &home,
        ".config/writfold/harness.toml",
        "[usage]\nrecord = false\n",
    );
    assert!(!records(Some(&home), std::slice::from_ref(&on)));
    let why = for_session(&[on], Some(&home)).err().unwrap_or_default();
    assert!(
        why.contains("line 3") && why.contains("record = true"),
        "{why}"
    );
    assert!(for_session(&[off], Some(&home)).is_ok());
}

/// `held` for reports is the operator's word alone; a project's `off` wins.
#[test]
fn a_project_turns_reports_off_and_never_holds_them() {
    let dir = scratch("report");
    let home = dir.join("home");
    assert_eq!(
        for_session(&[], None).map(|s| s.report),
        Ok(Standing::Ask),
        "asks by default"
    );
    file(
        &home,
        ".config/writfold/harness.toml",
        "[hold]\nscopes = [\"report\"]\n",
    );
    let held = for_session(&[], Some(&home)).map(|s| s.report);
    assert_eq!(held, Ok(Standing::Held));
    let off = file(&dir, "off/harness.toml", "[never]\nscopes = [\"report\"]\n");
    let got = for_session(&[off], Some(&home)).map(|s| s.report);
    assert_eq!(got, Ok(Standing::Off));
    for (name, body) in [
        ("held", "[hold]\nscopes = [\"report\"]\n"),
        ("table", "[reports]\n"),
        ("to", "[reports]\nto = \"a/b\"\n"),
    ] {
        let project = file(&dir, &format!("{name}/harness.toml"), body);
        let refused = for_session(&[project], None);
        assert!(
            refused.as_ref().is_err_and(|why| why.contains("line ")),
            "{name}: {refused:?}"
        );
    }
}

#[test]
fn the_operators_deny_list_is_read_or_the_session_does_not_start() {
    let dir = scratch("deny");
    let home = dir.join("home");
    file(
        &home,
        ".config/writfold/harness.toml",
        "[reports]\ndeny = \"report-deny.toml\"\nto = \"fork/writfold\"\n",
    );
    let missing = for_session(&[], Some(&home));
    assert!(
        missing
            .as_ref()
            .is_err_and(|why| why.contains("report-deny.toml")),
        "{missing:?}"
    );
    let list = home.join(".config/writfold/report-deny.toml");
    let good =
        "schema = \"writfold-deny/1\"\naudience = \"report\"\nrules = [\"codename: bluefin\"]\n";
    assert!(fs::write(&list, good.replace("report\"", "tracker\"")).is_ok());
    assert!(for_session(&[], Some(&home)).is_err(), "another audience");
    assert!(fs::write(&list, good).is_ok());
    assert!(for_session(&[], Some(&home)).is_ok());
    let said = reports(Some(&home)).unwrap_or_default();
    assert_eq!(
        (said.to.as_str(), said.deny.rules.len()),
        ("fork/writfold", 1)
    );
}
