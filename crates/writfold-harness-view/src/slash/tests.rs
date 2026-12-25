use super::*;

fn held(id: u64, once: bool) -> Granted {
    Granted {
        id,
        once,
        reach: "the network".into(),
        words: "gh pr".into(),
        digest: "sha256:ab".into(),
    }
}

fn ids(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.id.as_str()).collect()
}

/// The rows alone, with no model known.
fn rows(typed: &str, approvals: &[Granted]) -> Vec<Row> {
    let models = Models::default();
    let known = Known {
        approvals,
        models: &models,
        sessions: &Sessions::default(),
        drafts: &Default::default(),
        declared: &Default::default(),
        loaded: &Default::default(),
    };
    super::rows(typed, known).1
}

const ENTER: Key = Key::List(list::Key::Enter);
const DOWN: Key = Key::List(list::Key::Down);

#[test]
fn a_line_is_a_command_a_refusal_or_a_prompt() {
    for (line, want) in [
        ("/help", Command::Help),
        ("/approvals", Command::Approvals),
        (" /approvals revoke 3 ", Command::Revoke(3)),
        ("/model", Command::Models),
        ("/resume", Command::Sessions),
        ("/new", Command::New),
        ("/login", Command::Login),
        ("/logout", Command::Logout),
        ("/status", Command::Status),
        ("/usage", Command::Usage),
        ("/compact", Command::Compact(String::new())),
        (
            "/compact keep  the why",
            Command::Compact("keep  the why".into()),
        ),
        ("/diff", Command::Diff),
        ("/kb", Command::Kb(String::new())),
        ("/kb find \"a  b\" c", Command::Kb("find \"a  b\" c".into())),
        ("/skills", Command::Skills),
        ("/skills rust", Command::Load("rust".into())),
        ("/agents", Command::Agents),
        ("/agents reviewer", Command::Agent("reviewer".into())),
        ("/cost", Command::Usage),
        ("/quit", Command::Quit),
        ("/exit", Command::Quit),
    ] {
        assert_eq!(parse(line), Ok(want), "{line}");
    }
    for prompt in [
        "fix the bug",
        "/home/u/x.rs fails to build",
        "/etc/hosts",
        "/tmp/a",
        "/Users is empty",
        "// a comment",
        "/x.rs",
    ] {
        assert_eq!(parse(prompt), Err(Refused::NotACommand), "{prompt}");
    }
    for unknown in ["/nope", "/", "/help me", "/approvals revoke x"] {
        assert!(
            matches!(parse(unknown), Err(Refused::Unknown(_))),
            "{unknown}"
        );
    }
}

/// Every command the list shows is one `parse` runs, and the first of them
/// only show something.
#[test]
fn the_list_holds_only_commands_that_run() {
    for row in rows("/", &[]) {
        assert!(parse(&row.id).is_ok(), "{}", row.id);
    }
    assert_eq!(rows("/", &[])[0].id, "/help");
}

#[test]
fn the_list_offers_what_begins_with_the_text_and_a_revoke_per_session_approval() {
    let given = [held(1, false), held(2, true), held(3, false)];
    assert_eq!(rows("/", &given).len(), COMMANDS.len());
    assert_eq!(
        ids(&rows("/approvals", &given)),
        ["/approvals", "/approvals revoke 1", "/approvals revoke 3"]
    );
    assert_eq!(
        ids(&rows("/approvals ", &given)),
        ["/approvals revoke 1", "/approvals revoke 3"]
    );
    assert_eq!(ids(&rows("/lo", &given)), ["/login", "/logout"]);
    assert!(rows("/x", &given).is_empty());
}

#[test]
fn enter_runs_the_focused_row_tab_fills_it_in_and_esc_closes_without_running() {
    let given = [held(1, false)];
    let list = rows("/approvals", &given);
    let mut menu = Menu::default();
    assert_eq!(menu.key(DOWN, "/approvals", &list), None);
    assert_eq!(
        menu.key(ENTER, "/approvals", &list),
        Some(Did::Run("/approvals revoke 1".into()))
    );
    assert_eq!(
        menu.key(Key::Tab, "/approvals", &list),
        Some(Did::Fill("/approvals revoke 1".into()))
    );
    assert_eq!(menu.key(Key::Esc, "/approvals", &list), None);
    assert!(!menu.shows("/approvals"));
    menu.typed();
    assert!(menu.shows("/") && menu.shows("/a"));
    for not in ["a", "/a\nb", "/home/u/x.rs", "/home/u/x.rs fails"] {
        assert!(!menu.shows(not), "{not}");
    }
}

#[test]
fn enter_with_nothing_matching_runs_what_was_typed() {
    let mut menu = Menu::default();
    assert_eq!(
        menu.key(ENTER, " /nope ", &[]),
        Some(Did::Run("/nope".into()))
    );
    assert_eq!(menu.key(Key::Tab, "/nope", &[]), None);
}

#[test]
fn help_names_the_version_every_command_and_the_keys() {
    let text: Vec<String> = help("1.2.3").into_iter().map(|line| line.text).collect();
    let text = text.join("\n");
    assert!(
        text.starts_with("Writfold 1.2.3\n\nCommands\n  /help "),
        "{text}"
    );
    for (run, does) in COMMANDS {
        assert!(text.contains(run) && text.contains(does), "{run}");
    }
    for want in [
        "alt+enter  a new line",
        "esc        interrupt",
        "In the pager",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
}

#[test]
fn model_takes_an_effort_and_force_at_its_end() {
    let set = |id: &str, effort: Option<&str>, force| {
        let choice = writfold_harness::event::ModelChoice {
            id: id.into(),
            effort: effort.map(str::to_owned),
        };
        Ok(Command::Model(choice, force))
    };
    assert_eq!(parse("/model a"), set("a", None, false));
    assert_eq!(parse("/model a high"), set("a", Some("high"), false));
    assert_eq!(parse("/model a --force"), set("a", None, true));
    assert_eq!(parse("/model a high --force"), set("a", Some("high"), true));
    assert!(matches!(
        parse("/model a high more"),
        Err(Refused::Unknown(_))
    ));
}

#[test]
fn effort_takes_one_word_and_thinking_is_read_as_it() {
    let set = |word: Option<&str>, force| {
        Ok(Command::Effort {
            word: word.map(str::to_owned),
            force,
        })
    };
    assert_eq!(parse("/effort"), Ok(Command::Efforts));
    assert_eq!(parse("/thinking"), Ok(Command::Efforts));
    assert_eq!(parse("/effort high"), set(Some("high"), false));
    assert_eq!(parse("/thinking high"), set(Some("high"), false));
    assert_eq!(parse("/effort default"), set(None, false));
    assert_eq!(parse("/effort high --force"), set(Some("high"), true));
    for line in ["/effort a b", "/effort --force", "/thinking a b"] {
        assert_eq!(
            parse(line),
            Err(Refused::Unknown(line.to_owned())),
            "{line}"
        );
    }
    for typed in ["/th", "/thinking", "/ef", "/effort"] {
        assert_eq!(ids(&rows(typed, &[])), ["/effort"], "{typed}");
    }
}
