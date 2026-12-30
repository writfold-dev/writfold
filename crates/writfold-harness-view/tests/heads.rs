//! A call's head (#1310) and what a terminal would act on (#1315): in the
//! transcript a command is its first line on two rows at most and one row
//! that counts the rest; in the pager it is whole.
use writfold_harness::{
    event::View,
    id::{AgentId, CallId},
    site::Site,
    tool::Status,
};
use writfold_harness_view::cells::{Draw, Room, cells as text_cells};
use writfold_harness_view::{
    layout::{self},
    line::{Join, Line},
    scene::Scene,
    tape::{ascii_cells, cells},
    transcript::transcript,
};

fn rooms() -> [Room; 4] {
    let room = |width, measure| Room {
        draw: Draw::Full,
        width,
        measure,
    };
    [
        room(60, cells),
        room(80, cells),
        room(160, cells),
        room(100, ascii_cells),
    ]
}

/// A command of `lines` lines, the first of them `first`.
fn script(first: &str, lines: usize) -> String {
    let mut out = first.to_owned();
    for at in 1..lines {
        out.push_str(&format!("\nprint('step {at}')"));
    }
    out
}

fn started(scene: &mut Scene, agent: AgentId, subject: &str) {
    scene.apply(&View::CallStarted {
        agent,
        call: CallId(1),
        tool: "run".into(),
        subject: subject.into(),
    });
}

fn finished(scene: &mut Scene) {
    scene.apply(&View::CallFinished {
        pictures: Vec::new(),
        call: CallId(1),
        status: Status::Ok,
        trailer: "# exit=0".into(),
        did: Vec::new(),
    });
}

fn refused(scene: &mut Scene, agent: AgentId, subject: &str) {
    scene.apply(&View::Refused {
        agent,
        call: Some(CallId(1)),
        site: Site::PreTool,
        reason: "not here".into(),
        fix: Some("do the other thing".into()),
        head: Some(("run".into(), subject.into())),
        parts: None,
    });
}

/// The transcript's three kinds of call with this subject: running,
/// returned and refused.
fn kinds(subject: &str) -> [Scene; 3] {
    let mut running = Scene::default();
    started(&mut running, AgentId::MAIN, subject);
    let mut returned = running.clone();
    finished(&mut returned);
    let mut denied = Scene::default();
    refused(&mut denied, AgentId::MAIN, subject);
    [running, returned, denied]
}

fn live(scene: &Scene, room: Room) -> Vec<Line> {
    (scene.blocks.iter())
        .flat_map(|block| layout::lines(block, room))
        .collect()
}

fn width(line: &Line, room: Room) -> usize {
    text_cells(&line.text, room.measure)
}

/// The rows above the count row or the first row of what the call printed:
/// the head's.
fn head_rows(rows: &[Line]) -> usize {
    (rows.iter())
        .position(|row| row.joins == Join::Added || row.text.starts_with("  \u{23bf}"))
        .unwrap_or(rows.len())
}

#[test]
fn a_long_command_is_its_first_line_and_a_count() {
    let subject = script("cd site && python3 - <<'PY'", 45);
    for room in rooms() {
        for scene in kinds(&subject) {
            let rows = live(&scene, room);
            assert_eq!(rows[0].text, "\u{25cf} Run(cd site && python3 - <<'PY')");
            assert_eq!(rows[1].text, "  \u{2026} 44 more lines \u{b7} Ctrl+O");
            assert_eq!(rows[1].joins, Join::Added);
            assert!(rows.iter().all(|row| !row.text.contains("print(")));
            assert!(rows.iter().all(|row| !row.text.contains("\\n")));
            assert!(rows.iter().all(|row| width(row, room) <= room.width));
        }
    }
}

#[test]
fn a_long_first_line_is_two_rows_and_ends_in_a_mark() {
    for first in [
        "word ".repeat(200),
        "x".repeat(900),
        "漢".repeat(900),
        "one\u{1b}[31m two".repeat(40),
    ] {
        for lines in [1, 40] {
            for room in rooms() {
                for scene in kinds(&script(&first, lines)) {
                    let rows = live(&scene, room);
                    assert_eq!(head_rows(&rows), 2, "{rows:?}");
                    assert!(rows[1].text.ends_with('\u{2026}'), "{}", rows[1].text);
                    assert!(rows.iter().all(|row| width(row, room) <= room.width));
                    let counted = rows.iter().any(|row| row.text.contains("39 more lines"));
                    assert_eq!(counted, lines == 40);
                }
            }
        }
    }
}

#[test]
fn a_short_command_has_no_count() {
    for scene in kinds("ls -la\n") {
        let rows = live(&scene, rooms()[0]);
        assert_eq!(rows[0].text, "\u{25cf} Run(ls -la)");
        assert!(rows.iter().all(|row| !row.text.contains("more line")));
    }
    for scene in kinds("a\nb") {
        let rows = live(&scene, rooms()[0]);
        assert_eq!(rows[1].text, "  \u{2026} 1 more line \u{b7} Ctrl+O");
    }
}

#[test]
fn a_running_call_keeps_its_height() {
    let mut scene = Scene::default();
    started(&mut scene, AgentId::MAIN, &script("sh <<'EOF'", 45));
    for room in rooms() {
        let mut scene = scene.clone();
        let mut heights = Vec::new();
        for at in 0..12 {
            scene.apply(&View::CallOutput {
                call: CallId(1),
                chunk: format!("line {at}\n"),
            });
            heights.push(live(&scene, room).len());
        }
        assert_eq!(heights[5..].iter().min(), heights[5..].iter().max());
    }
}

/// The text of the pager's head rows, their gutters off, a `┆` row joined
/// to the one above.
fn whole(rows: &[Line]) -> String {
    let mut out = String::new();
    for (at, row) in rows.iter().enumerate() {
        if row.text.starts_with("  \u{23bf}") {
            break;
        }
        if at > 0 && row.joins == Join::Break {
            out.push('\n');
        }
        out.push_str(&row.text[row.chrome..]);
    }
    out
}

#[test]
fn the_pager_holds_every_byte() {
    let subject = script(&format!("echo {}", "long-argument ".repeat(30)), 45);
    for room in rooms() {
        let [_, returned, _] = kinds(&subject);
        let rows = transcript(&returned, room, None);
        assert_eq!(whole(&rows), format!("Run({subject})"));
        assert!(rows.iter().any(|row| row.text.starts_with("\u{2506} ")));
        assert!(rows.iter().all(|row| width(row, room) <= room.width));
        let [_, _, denied] = kinds(&subject);
        let rows = transcript(&denied, room, None);
        let end = rows.iter().position(|row| row.text.contains("not here"));
        let end = end.unwrap_or(0);
        let shown: String = rows[..end]
            .iter()
            .map(|row| &row.text[row.chrome..])
            .collect();
        // A refused head in the pager is every line of it too.
        assert!(shown.contains("print('step 44')"), "{shown}");
    }
}

#[test]
fn a_childs_call_folds_and_an_opened_agent_names_no_key() {
    let child = AgentId(1);
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: child,
        parent: Some(AgentId::MAIN),
        name: "helper".into(),
    });
    started(&mut scene, child, &script("python3 - <<'PY'", 45));
    finished(&mut scene);
    for room in rooms() {
        let rows = live(&scene, room);
        assert!(rows.iter().any(|row| row.text.contains("44 more lines")));
        assert!(rows.iter().all(|row| !row.text.contains("print(")));
        // Ctrl+O on the main screen shows it, marked as the child's.
        let pager = transcript(&scene, room, None);
        assert!(pager.iter().any(|row| row.text.contains("step 44")));
        // On the opened agent's screen Ctrl+O goes back.
        let opened = transcript(&scene, room, Some(child));
        let count = opened.iter().find(|row| row.joins == Join::Added);
        assert_eq!(
            count.map(|row| row.text.as_str()),
            Some("  \u{2026} 44 more lines")
        );
    }
}
