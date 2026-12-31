use super::*;
use crate::{
    declared::{self, Declared},
    drafts::{self, Drafts},
    models::Models,
    sessions::{self, Sessions},
};
use std::collections::BTreeSet;
use writfold_harness::event::Granted;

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
        ("/login", Command::Login(None)),
        ("/login alpha", Command::Login(Some("alpha".into()))),
        ("/logout", Command::Logout(None)),
        ("/logout alpha", Command::Logout(Some("alpha".into()))),
        ("/status", Command::Status),
        ("/usage", Command::Usage),
        ("/compact", Command::Compact(String::new())),
        (
            "/compact keep  the why",
            Command::Compact("keep  the why".into()),
        ),
        ("/diff", Command::Diff),
        ("/undo", Command::Undo(None)),
        ("/undo 4", Command::Undo(Some(4))),
        ("/reports", Command::Report(None)),
        ("/reports r1", Command::Report(Some("r1".into()))),
        ("/kb", Command::Kb(String::new())),
        ("/kb find \"a  b\" c", Command::Kb("find \"a  b\" c".into())),
        ("/skills", Command::Skills),
        ("/skills rust", Command::Load("rust".into())),
        ("/agents", Command::Agents(None)),
        ("/agents reviewer", Command::Agents(Some("reviewer".into()))),
        ("/find rebuild_fails", Command::Find("rebuild_fails".into())),
        ("/find", Command::Find(String::new())),
        ("\u{FEFF}/work /tmp/a", Command::Work("/tmp/a".into())),
        (
            "\u{FEFF}\u{FEFF}/mode flow",
            Command::Mode(Some(writfold_harness::event::Mode::Flow)),
        ),
        (
            "\u{FEFF}/find error line",
            Command::Find("error line".into()),
        ),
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
    for want in ["A-ENTER  a new line", "ESC      stop", "In the pager"] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    let enhanced = help_with("1.2.3", true)
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        enhanced.contains("S-ENTER  a new line"),
        "missing S-ENTER in:\n{enhanced}"
    );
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

#[test]
fn plan_lists_show_plan_and_models_rank_through_words() {
    // `/plan` matches `/show-plan` (decision 6) and marks `plan` inside `/show-plan`.
    let plan_rows = rows("/plan", &[]);
    assert_eq!(ids(&plan_rows), ["/show-plan"]);
    assert_eq!(plan_rows[0].marks, [(6, 10)]);
    // Any case matches commands.
    assert_eq!(ids(&rows("/PLAN", &[])), ["/show-plan"]);
    // With no letters `/` keeps the exact table order regardless of length, and has no marks.
    let all = rows("/", &[]);
    let want: Vec<&str> = COMMANDS.iter().map(|(run, _)| *run).collect();
    assert_eq!(ids(&all), want);
    assert!(all.iter().all(|row| row.marks.is_empty()));
    // Exact stands before prefix, prefix before run.
    let model_rows = models::rows(
        &Models {
            header: "m".into(),
            all: vec![
                models::Known {
                    id: "x-pro-max".into(),
                    ..Default::default()
                },
                models::Known {
                    id: "pro-long".into(),
                    ..Default::default()
                },
                models::Known {
                    id: "pro".into(),
                    ..Default::default()
                },
                models::Known {
                    id: "pro-s".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        "/model PRO",
    )
    .map(|(_, rows)| rows)
    .unwrap_or_default();
    assert_eq!(
        model_rows
            .iter()
            .map(|r| r.label.as_str())
            .collect::<Vec<_>>(),
        ["pro", "pro-s", "pro-long", "x-pro-max"]
    );
    assert_eq!(model_rows[0].marks, [(0, 3)]);
    assert_eq!(model_rows[3].marks, [(2, 5)]);
}

#[test]
fn declared_sessions_and_drafts_rank_and_mark_through_words() {
    // Skills & agents: shorter first then by name; empty keeps source order.
    let def = |id: &str| declared::Def {
        id: id.into(),
        ..Default::default()
    };
    let declared = Declared {
        skills: vec![def("z-long-review"), def("rev-b"), def("rev-a"), def("rev")],
        agents: vec![def("sub-check"), def("check")],
    };
    let loaded = BTreeSet::new();
    fn labels(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.label.as_str()).collect()
    }
    let empty_skills = declared::rows(&declared, &loaded, "/skills ")
        .map(|(_, r)| r)
        .unwrap_or_default();
    assert_eq!(
        labels(&empty_skills),
        ["z-long-review", "rev-b", "rev-a", "rev"]
    );
    let skill_rows = declared::rows(&declared, &loaded, "/skills REV")
        .map(|(_, r)| r)
        .unwrap_or_default();
    assert_eq!(
        labels(&skill_rows),
        ["rev", "rev-a", "rev-b", "z-long-review"]
    );
    assert_eq!(skill_rows[3].marks, [(7, 10)]);
    let agent_rows = declared::rows(&declared, &loaded, "/agents CHECK")
        .map(|(_, r)| r)
        .unwrap_or_default();
    assert_eq!(labels(&agent_rows), ["check", "sub-check"]);
    assert_eq!(agent_rows[1].marks, [(4, 9)]);
    // Sessions & reports: best class across fields, newest first inside a class.
    let sessions = Sessions {
        header: "s".into(),
        all: vec![
            sessions::Session {
                id: "9999-longer".into(),
                first: Some("fix bug".into()),
                ..Default::default()
            },
            sessions::Session {
                id: "1111".into(),
                first: Some("fix".into()),
                ..Default::default()
            },
            sessions::Session {
                id: "fix-id".into(),
                first: Some("other".into()),
                ..Default::default()
            },
        ],
    };
    let srows = sessions::rows(&sessions, "/resume FIX")
        .map(|(_, r)| r)
        .unwrap_or_default();
    assert_eq!(labels(&srows), ["1111", "9999-longer", "fix-id"]);
    assert_eq!(srows[2].marks, [(0, 3)]);
    let drafts = Drafts {
        header: "d".into(),
        all: vec![
            drafts::Listed {
                id: "aaaa-long".into(),
                about: "alpha-long".into(),
                title: "first".into(),
                ..Default::default()
            },
            drafts::Listed {
                id: "bbbb".into(),
                about: "alpha".into(),
                title: "second".into(),
                ..Default::default()
            },
        ],
    };
    let drows = drafts::rows(&drafts, "/reports ALPHA")
        .map(|(_, r)| r)
        .unwrap_or_default();
    assert_eq!(labels(&drows), ["bbbb", "aaaa-long"]);
}
