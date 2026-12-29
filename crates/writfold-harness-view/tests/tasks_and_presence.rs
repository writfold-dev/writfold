//! Golden frame & invariant tests for background task rows and 5-word presence (#950, #1604).
use writfold_harness::{
    event::{Stopper, TaskHow as How, TaskView, View},
    id::AgentId,
};
use writfold_harness_view::{
    cells::{Declared, Draw, Room, assert_frame},
    picker::Item,
    presence::Word,
    rows::rows_with,
    scene::Scene,
    status::{self, Fields, Held, Place, StatusWord},
    tape::{ascii_cells, cells, render_lines},
};

fn room(width: usize, ascii: bool) -> Room {
    Room {
        width,
        measure: if ascii { ascii_cells } else { cells },
        draw: if ascii { Draw::Marks } else { Draw::Full },
    }
}

fn fields_with(word: Word, phrase: &str) -> Fields {
    Fields {
        place: Place {
            folder: Some("~/src/harbor".into()),
            branch: Some("main".into()),
            ..Place::default()
        },
        model: Some("gpt-6.3-astra".into()),
        presence: Some(StatusWord {
            word,
            phrase: phrase.to_owned(),
        }),
        ..Fields::default()
    }
}

#[test]
fn five_presence_words_fit_at_119_100_80_60_and_ascii() {
    let cases = [
        (Word::Working, "3 running"),
        (Word::Asking, "2 running"),
        (Word::Waiting, "2 of 3 wakes left"),
        (Word::Held, "3 wakes used · send a prompt to go on"),
        (Word::Idle, "1 running"),
    ];
    for (word, phrase) in cases {
        let fields = fields_with(word, phrase);
        for (width, ascii) in [
            (119, false),
            (100, false),
            (80, false),
            (60, false),
            (119, true),
            (60, true),
        ] {
            let r = room(width, ascii);
            let lines = status::lines(
                &fields,
                Held::Prompt {
                    working: word == Word::Working,
                    rows: true,
                },
                None,
                r,
                40,
            );
            assert_frame(&lines, r, &Declared::default());
            let rendered = render_lines("status", &lines, ascii);
            assert!(
                rendered.contains(word.as_str()),
                "{word:?} missing at width={width} ascii={ascii}:\n{rendered}"
            );
        }
    }
}

fn sample_task_scene() -> Scene {
    let mut scene = Scene::default();
    scene.clock(34 * 60_000);
    scene.apply(&View::Task(TaskView::Started {
        id: 1,
        owner: AgentId::MAIN,
        command: "npm run dev -- --port 4010".into(),
        why: "dev server".into(),
        marked: false,
        started_ms: 0,
    }));
    scene.apply(&View::Task(TaskView::Output {
        id: 1,
        lines: 214,
        last_line: "ready on http://127.0.0.1:4010".into(),
    }));
    scene.apply(&View::Task(TaskView::Started {
        id: 2,
        owner: AgentId::MAIN,
        command: "cargo test -p harbor".into(),
        why: "ci watch".into(),
        marked: true,
        started_ms: 29 * 60_000,
    }));
    scene.apply(&View::Task(TaskView::Started {
        id: 3,
        owner: AgentId::MAIN,
        command: "cargo bench --bench resolve".into(),
        why: String::new(),
        marked: true,
        started_ms: 31 * 60_000,
    }));
    scene.apply(&View::Task(TaskView::Ended {
        id: 3,
        how: How::Exit {
            code: 101,
            whole: true,
        },
        ended_ms: 34 * 60_000,
    }));
    scene
}

#[test]
fn task_rows_at_idle_fit_100_60_and_ascii_and_ask_for_no_wake() {
    let scene = sample_task_scene();
    // Idle session with tasks and no child asks for NO per-second wake (#950).
    assert_eq!(scene.next_second(), None);

    for (width, ascii) in [(100, false), (60, false), (100, true), (60, true)] {
        let r = room(width, ascii);
        let (lines, hits) = rows_with(&scene, r, Some(Item::Task(2)), 24);
        assert_frame(&lines, r, &Declared::default());
        assert_eq!(
            hits,
            [
                Some(Item::Task(1)),
                Some(Item::Task(2)),
                Some(Item::Task(3))
            ]
        );
        let rendered = render_lines("tasks", &lines, ascii);
        assert!(
            rendered.contains("task 1") && rendered.contains("running 34m"),
            "{rendered}"
        );
        assert!(
            rendered.contains("task 3") && rendered.contains("exit 101"),
            "{rendered}"
        );
    }
}

#[test]
fn tasks_fold_with_agents_and_render_wake_and_held_host_rows() {
    let mut scene = sample_task_scene();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::AgentAdded {
        agent: AgentId(1),
        parent: Some(AgentId::MAIN),
        name: "rev".into(),
    });
    scene.apply(&View::AgentAdded {
        agent: AgentId(2),
        parent: Some(AgentId::MAIN),
        name: "test".into(),
    });
    for id in 4..=6_u64 {
        scene.apply(&View::Task(TaskView::Started {
            id,
            owner: AgentId::MAIN,
            command: format!("watch {id}"),
            why: String::new(),
            marked: false,
            started_ms: 0,
        }));
    }
    let (folded, hits) = rows_with(&scene, room(100, false), Some(Item::Agent(AgentId(1))), 24);
    assert_eq!(folded.len(), 5, "4 rows + 1 fold summary");
    assert_eq!(hits.last().copied().flatten(), None);
    let summary = &folded[4].text;
    assert!(
        summary.contains("more") && summary.contains("task"),
        "{summary}"
    );

    scene.apply(&View::Task(TaskView::Ended {
        id: 2,
        how: How::Stopped(Stopper::Operator),
        ended_ms: 34 * 60_000,
    }));
    scene.apply(&View::Task(TaskView::Woken {
        note: "task 3 ended: exit 101".into(),
        wake_num: Some(1),
        wake_limit: 3,
    }));
    scene.apply(&View::Task(TaskView::Held { wakes: 3, limit: 3 }));
    let host_texts: Vec<&str> = scene.blocks.iter().map(|b| b.head.as_str()).collect();
    assert!(
        host_texts
            .iter()
            .any(|h| h.contains("task 3 ended: exit 101"))
    );
    assert!(
        host_texts
            .iter()
            .any(|h| h.contains("Writfold has woken 3 of 3 times"))
    );
    let stopped_row = rows_with(&scene, room(100, false), None, 40).0;
    assert!(
        stopped_row
            .iter()
            .any(|l| l.text.contains("stopped by you"))
    );
}
