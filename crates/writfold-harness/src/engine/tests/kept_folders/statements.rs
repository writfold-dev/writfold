//! Statement-grammar command rules and `/mode` provenance vs `decide` (#1354).
use super::super::batch::{started, want};
use super::{asks, finish, judged, runs};
use crate::event::{Command, Event, Mode, Now, Row, View};
use crate::standings::{FileStatement, Reach, Rules, ScopeKind, Standings, StatementTable};
use crate::tool::Kind;
use writfold_core::guard::Decision;
use writfold_core::native::approval::Standing;
use writfold_core::native::authority::{self, Act, At, Effect};

#[test]
fn network_and_outside_command_statements_handle_unreadable_commands_safely() {
    let mut standings = super::super::kept::nothing_said();
    standings.rules = Rules {
        held_network_cmds: vec![vec!["gh".into(), "issue".into(), "list".into()]],
        never_network_cmds: vec![(vec!["curl".into()], false)],
        ask_outside_cmds: vec![(vec!["rm".into()], false)],
        ..Rules::default()
    };
    let mut engine = started().with_standings(standings);

    let mut gh = want("run", Kind::Shell, "gh issue list --limit 5");
    gh.args = r#"{"network":true,"why":"list"}"#.into();
    let out = judged(&mut engine, gh);
    assert!(
        runs(&out) && !asks(&out),
        "held network:gh issue list should run"
    );
    finish(&mut engine, &out);

    let mut unreadable = want("run", Kind::Shell, "sh -c \"$cmd\"");
    unreadable.args = r#"{"network":true,"why":"net"}"#.into();
    let out = judged(&mut engine, unreadable);
    assert!(
        !runs(&out) && !asks(&out),
        "unreadable command must be refused by [never]"
    );

    let mut hold_only = super::super::kept::nothing_said();
    hold_only.rules.held_network_cmds = vec![vec!["gh".into(), "issue".into(), "list".into()]];
    let mut eng_hold = started().with_standings(hold_only);
    let mut bad_gh = want("run", Kind::Shell, "gh issue $sub");
    bad_gh.args = r#"{"network":true,"why":"net"}"#.into();
    let out = judged(&mut eng_hold, bad_gh);
    assert!(
        asks(&out) && !runs(&out),
        "expanding command must not be held"
    );

    let mut ask_only = super::super::kept::nothing_said();
    ask_only.rules.ask_outside_cmds = vec![(vec!["rm".into()], false)];
    let mut eng_rm = started().with_standings(ask_only);
    let mut rm = want("run", Kind::Shell, "eval $line");
    rm.args = r#"{"outside":true,"why":"clean"}"#.into();
    let out = judged(&mut eng_rm, rm);
    assert!(asks(&out) && !runs(&out), "{out:?}");
}

fn sample_standings() -> Standings {
    let mut standings = Standings::default().says(&[
        (Reach::Network, Standing::Held),
        (Reach::Publish, Standing::Ask),
    ]);
    standings.project.deliver = Some(Standing::Off);
    standings.rules.statements = vec![
        FileStatement {
            table: StatementTable::Hold,
            own: true,
            file: "harness.toml".into(),
            line: 3,
            scope: "network".into(),
            kind: ScopeKind::Network,
            target: None,
        },
        FileStatement {
            table: StatementTable::Ask,
            own: true,
            file: "harness.toml".into(),
            line: 5,
            scope: "publish".into(),
            kind: ScopeKind::Publish,
            target: None,
        },
        FileStatement {
            table: StatementTable::Never,
            own: false,
            file: ".writfold/harness.toml".into(),
            line: 4,
            scope: "deliver".into(),
            kind: ScopeKind::Deliver,
            target: None,
        },
    ];
    standings
}

const MODE_CASES: [(Row, Act, At); 12] = [
    (Row::Change, Act::Write, At::Tree),
    (Row::Commit, Act::Commit, At::Tree),
    (Row::Network, Act::Reach, At::Beyond),
    (Row::Web, Act::Fetch, At::Beyond),
    (Row::ReadOutside, Act::Read, At::Beyond),
    (Row::SignIn, Act::Read, At::Guarded),
    (Row::WriteOutside, Act::Write, At::Beyond),
    (Row::Push, Act::Push, At::Beyond),
    (Row::Publish, Act::Publish, At::Tree),
    (Row::Delivery, Act::Deliver, At::Tree),
    (Row::Outside, Act::Run, At::Guarded),
    (Row::Reserved, Act::Write, At::Reserved),
];

#[test]
fn mode_screen_shows_statement_source_and_matches_decide_for_every_mode() {
    let mut engine = started().with_standings(sample_standings());
    let out = engine.step(Event::ShowModes);
    let screen = out.iter().find_map(|cmd| match cmd {
        Command::Show(View::Modes(screen)) => Some(screen),
        _ => None,
    });
    assert!(screen.is_some());
    let Some(screen) = screen else { return };
    let auto_rows = screen
        .modes
        .iter()
        .find(|(m, _)| *m == Mode::Auto)
        .map(|(_, rows)| rows);
    assert!(auto_rows.is_some());
    let Some(auto_rows) = auto_rows else { return };
    let src = |kind: Row| {
        auto_rows
            .iter()
            .find(|r| r.row == kind)
            .and_then(|r| r.source.as_ref())
            .map(|s| (s.file.as_str(), s.line))
    };
    assert_eq!(src(Row::Network), Some(("harness.toml", 3)));
    assert_eq!(src(Row::Delivery), Some((".writfold/harness.toml", 4)));

    for (mode, rows) in &screen.modes {
        for &(kind, act, at) in &MODE_CASES {
            let mut said = engine.authority_in(*mode);
            if kind == Row::Web {
                engine.web_said(&mut said);
            }
            let effect = Effect {
                act,
                at,
                name: Vec::new(),
                call: 0,
            };
            let expected = match authority::decide(&said, &effect, true, true).word {
                Decision::Pass => Now::Runs,
                Decision::Ask => Now::Asks,
                Decision::Deny => Now::Refused,
            };
            let actual = rows.iter().find(|r| r.row == kind).map(|r| r.now);
            assert_eq!(
                actual,
                Some(expected),
                "mode {mode:?} row {kind:?} diverged"
            );
        }
    }
}
