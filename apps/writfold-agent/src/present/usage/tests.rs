//! The screen asks the engine for nothing, leaves the session as it was,
//! and gives way to a box.
use super::*;
use crate::{edge::Input, load::agents, theme::cells};
use writfold_harness::{
    event::{Spent, View},
    id::{AgentId, CallId, RequestId},
};
use writfold_harness_view::{status::Fields, usage::Key};

const SIZE: Size = Size {
    width: 100,
    height: 16,
};

fn submit(present: &mut Present, screen: &mut Inline<Vec<u8>>, scene: &Scene) -> io::Result<Step> {
    let empty = Input::Draft {
        text: String::new(),
        cursor: 0,
    };
    let step = present.input(Input::Submit("/usage".into()), screen, scene, SIZE)?;
    present.input(empty, screen, scene, SIZE)?;
    Ok(step)
}

/// What the screen's reader can send while it is open.
fn inputs() -> Vec<Input> {
    let moved = [
        Key::Left,
        Key::Right,
        Key::Number(2),
        Key::Up,
        Key::Down,
        Key::PageUp,
        Key::PageDown,
        Key::Top,
        Key::Bottom,
    ];
    let keys = moved.map(|key| Input::Screen(ScreenKey::Move(key)));
    let rest = [Input::Screen(ScreenKey::Close), Input::Resize];
    keys.into_iter().chain(rest).collect()
}

/// Every run of up to three keys on the screen, over a session with agents:
/// no step but to go on, so no event reaches the engine; the scene is not
/// changed; and after leaving, the draft is what it was.
#[test]
fn no_key_on_the_screen_asks_the_engine_for_anything() -> io::Result<()> {
    let (inputs, scene) = (inputs(), agents());
    let count = inputs.len();
    for tape in 0..count.pow(3) {
        let mut present = Present::new(Fields::default(), cells);
        let mut screen = Inline::new(Vec::new());
        assert_eq!(submit(&mut present, &mut screen, &scene)?, Step::Continue);
        assert!(present.paging() && present.shared.screen(), "it is open");
        present.surface.load("half a thought");
        let before = scene.clone();
        let mut rest = tape;
        for at in 0..3 {
            let input = inputs.get(rest % count).cloned().unwrap_or(Input::Resize);
            let step = present.input(input, &mut screen, &scene, SIZE)?;
            assert_eq!(step, Step::Continue, "tape {tape}");
            present.paint(1_000 * at, &mut screen, &scene, SIZE, "idle")?;
            rest /= count;
        }
        let close = Input::Screen(ScreenKey::Close);
        assert_eq!(
            present.input(close, &mut screen, &scene, SIZE)?,
            Step::Continue
        );
        assert!(!present.paging() && !present.shared.screen());
        assert_eq!(present.surface.typed(), "half a thought");
        assert_eq!(scene, before);
    }
    Ok(())
}

fn last_frame(screen: Inline<Vec<u8>>) -> io::Result<String> {
    let out = String::from_utf8_lossy(&screen.finish()?).into_owned();
    Ok(out)
}

/// A response that arrives while the screen is open shows at the next
/// frame, and a frame that changed nothing writes nothing.
#[test]
fn the_screen_follows_the_session_and_repaints_only_a_change() -> io::Result<()> {
    let mut scene = agents();
    let mut present = Present::new(Fields::default(), cells);
    let mut screen = Inline::new(Vec::new());
    submit(&mut present, &mut screen, &scene)?;
    assert!(
        present
            .paint(0, &mut screen, &scene, SIZE, "idle")?
            .is_some_and(|bytes| bytes > 0)
    );
    present
        .clock
        .mark(writfold_harness_view::clock::Cause::Stream);
    assert_eq!(
        present.paint(1_000, &mut screen, &scene, SIZE, "idle")?,
        Some(0)
    );
    scene.apply(&View::Usage {
        agent: AgentId::MAIN,
        spent: Spent {
            requests: 4_321,
            ..Spent::default()
        },
        context: None,
    });
    present
        .clock
        .mark(writfold_harness_view::clock::Cause::Stream);
    assert!(
        present
            .paint(2_000, &mut screen, &scene, SIZE, "idle")?
            .is_some_and(|bytes| bytes > 0)
    );
    assert!(last_frame(screen)?.contains("4321"));
    Ok(())
}

#[test]
fn a_request_that_waits_for_the_operator_closes_the_screen() -> io::Result<()> {
    let mut scene = agents();
    let mut present = Present::new(Fields::default(), cells);
    let mut screen = Inline::new(Vec::new());
    submit(&mut present, &mut screen, &scene)?;
    present.paint(0, &mut screen, &scene, SIZE, "idle")?;
    scene.apply(&View::Asked {
        request: RequestId(1),
        agent: AgentId::MAIN,
        call: CallId(1),
        place: 0,
        tool: "run".into(),
        subject: "git push origin main".into(),
        argv: None,
        question: None,
        detail: Box::default(),
    });
    present
        .clock
        .mark(writfold_harness_view::clock::Cause::Stream);
    present.paint(1_000, &mut screen, &scene, SIZE, "idle")?;
    assert!(!present.paging() && !present.shared.screen());
    let out = last_frame(screen)?;
    let after = out.rsplit("\x1b[?1049l").next().unwrap_or_default();
    assert!(after.contains("git push origin main"), "the box is shown");
    Ok(())
}

/// The refusal row repeats what a refusal for the limit said and names its
/// request; another failure is not one, and no time is said that the
/// provider did not say.
#[test]
fn a_refusal_for_the_limit_is_named_with_its_words() {
    let code = "subscription_sharing_usage_limit_exceeded";
    let said = plan::told(code, Some("Resets at 14:00.")).unwrap_or_default();
    let bare = plan::told(code, None).unwrap_or_default();
    let failed = |reasons: &[&str]| {
        let agent = AgentId::MAIN;
        let mut scene = Scene::default();
        scene.apply(&View::AgentAdded {
            agent,
            parent: None,
            name: "main".into(),
        });
        for (request, reason) in (1..).zip(reasons) {
            scene.apply(&View::RequestFailed {
                agent,
                request,
                reason: (*reason).to_owned(),
            });
        }
        refused(&scene)
    };
    let found = failed(&["the connection was lost", &said, "status 500"]);
    let (name, request, words) = found.unwrap_or_default();
    assert_eq!((name.as_str(), request), ("main", 2));
    assert!(words.starts_with("Resets at 14:00."), "{words}");
    let silent = failed(&[&bare]).unwrap_or_default().2;
    assert!(!silent.contains("eset"), "{silent}");
    assert_eq!(failed(&["status 500"]), None);
}

/// The record is read off this thread: the screen paints at once, and a
/// later frame has it (#884). Prints how long a year takes to be read and
/// painted.
#[test]
fn a_years_record_is_read_off_the_screens_thread_and_drawn() -> io::Result<()> {
    let dir = writfold_runtime::testdir::Dir::new("usage-shown")?;
    let at = dir.path().join("usage");
    let record = crate::usage::Record::at(at.clone());
    let today = crate::auth::now();
    for back in 0..364 {
        let day = crate::usage::day::local(today - back * 86_400);
        let used = writfold_harness::event::Used {
            total: None,
            input: Some(1_000 + back),
            cached: Some(10),
            output: Some(10),
            written: None,
            after: None,
        };
        for n in 0..40 {
            let line = crate::usage::line::Line::response(n, day.clone(), "key", "m", used, None);
            record.put(&line);
        }
    }
    let scene = agents();
    let mut present = Present::new(Fields::default(), cells);
    present.records(record);
    let mut screen = Inline::new(Vec::new());
    submit(&mut present, &mut screen, &scene)?;
    let opened = std::time::Instant::now();
    present.paint(0, &mut screen, &scene, SIZE, "idle")?;
    let first = opened.elapsed();
    let mut frame = 1;
    while (present.usage.as_ref()).is_some_and(|open| open.reading_record.is_some()) {
        std::thread::sleep(std::time::Duration::from_millis(1));
        // Nothing else marks the clock: the read's end does.
        present.paint(frame * 1_000, &mut screen, &scene, SIZE, "idle")?;
        frame += 1;
        assert!(opened.elapsed().as_secs() < 30, "the read never ended");
    }
    let all = opened.elapsed();
    let painting = std::time::Instant::now();
    present.usage_key(ScreenKey::Move(Key::Down), &mut screen, &scene, SIZE)?;
    present
        .clock
        .mark(writfold_harness_view::clock::Cause::Input);
    present.paint(frame * 1_000, &mut screen, &scene, SIZE, "idle")?;
    let key = painting.elapsed();
    eprintln!("first frame {first:?}, record read and drawn {all:?}, a key {key:?}");
    assert!(last_frame(screen)?.contains("Activity"));
    Ok(())
}
