use super::*;
use writfold_harness::{event::View, id::AgentId, id::CallId, tool::Status};
use writfold_harness_view::{line::Tone, live::Composer, tape};
use writfold_runtime::testdir::Dir;

/// An edit ends; its row is coloured from the file, and is not written to
/// the scrollback before that.
#[test]
fn an_edit_is_coloured_off_the_loop_and_then_written() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Dir::new("colours")?;
    std::fs::write(dir.join("a.rs"), "fn f() {}\nlet x = 2;\n")?;
    let mut scene = Scene::default();
    let call = CallId(1);
    scene.apply(&View::CallStarted {
        agent: AgentId::MAIN,
        call,
        tool: "edit".into(),
        subject: "a.rs".into(),
    });
    scene.apply(&View::CallOutput {
        call,
        chunk: "2 - let x = 1;\n2 + let x = 2;".into(),
    });
    scene.apply(&View::CallFinished {
        pictures: Vec::new(),
        call,
        status: Status::Ok,
        trailer: String::new(),
        did: Vec::new(),
    });
    let room = writfold_harness_view::cells::Room {
        draw: writfold_harness_view::cells::Draw::Full,
        width: 80,
        measure: tape::cells,
    };
    let mut colours = Colours::new(dir.to_path_buf(), &Default::default());
    let mut composer = Composer::default();
    colours.poll(&mut scene);
    let held = composer.compose(&scene, room, 20);
    assert!(held.commit.is_empty(), "{held:?}");
    let started = Instant::now();
    while !colours.poll(&mut scene) && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let written = composer.compose(&scene, room, 20);
    let keywords = (written.commit.iter())
        .flat_map(|line| line.runs())
        .filter(|(tone, _)| *tone == Tone::SynKeyword)
        .count();
    assert!(keywords >= 2, "{written:?}");
    Ok(())
}
