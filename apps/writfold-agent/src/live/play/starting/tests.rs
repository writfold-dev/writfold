use super::*;
use crate::edge::{Input, words::Said};
use crate::inline::Inline;
use crate::present::Size;
use writfold_harness_view::status::Fields;

/// Prompts queued while the session starts keep their own files: the same
/// words submitted again, without a file, take nothing from the first.
#[test]
fn a_queued_prompt_keeps_what_it_brings_and_a_twin_takes_nothing() -> std::io::Result<()> {
    let size = Size {
        width: 80,
        height: 24,
    };
    let (mut scene, mut screen) = (Scene::default(), Inline::new(Vec::new()));
    let mut present = Present::new(Fields::default(), crate::theme::cells);
    let mut starting = Starting::default();
    let brought = |path: &str| {
        Input::File(Said::Brought {
            skills: Vec::new(),
            places: Vec::new(),
            paths: vec![path.to_owned()],
            unlooked: Vec::new(),
            blocks: Vec::new(),
        })
    };
    let same = || Input::Submit("same".into());
    for input in [same(), brought("a"), same(), same(), brought("b"), same()] {
        let step = present.input(input, &mut screen, &scene, size)?;
        if step != Step::Continue {
            assert!(starting.take(step, (&mut present, &mut scene)).is_none());
        }
    }
    let sent: Vec<String> = (starting.queued(std::mem::take(&mut scene.waiting)))
        .into_iter()
        .map(|msg| match msg {
            Msg::Event(Event::Attach(attach)) => format!("with {}", attach.named.len()),
            Msg::Event(Event::Prompt { text, .. }) => text,
            _ => "other".to_owned(),
        })
        .collect();
    assert_eq!(sent, ["same", "with 1", "same", "same", "with 1", "same"]);
    Ok(())
}
