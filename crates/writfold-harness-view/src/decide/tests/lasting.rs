//! The box about a command that keeps running (#989).
use super::*;

#[test]
fn a_command_left_running_says_so_and_what_it_keeps_and_starts_on_no() {
    let mut ask = ask(
        1,
        "npm run dev -- --port 4010",
        Some(&["npm", "run", "dev"]),
    );
    ask.detail.rung = "the network".into();
    ask.detail.does = "use the network".into();
    ask.detail.adds = "network access".into();
    ask.detail.without = "no network".into();
    ask.detail.lasting = Some(writfold_harness::detail::Lasting {
        writable: Some(vec!["dist".into()]),
        network: true,
        hours: 8,
    });
    let asks = [ask];
    let reader = Reader::new(&asks, false);
    let painted = reader.boxed.paint(&asks, &|_| "main".into(), room(100));
    let text: Vec<&str> = painted
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    let text = text.join("\n");
    for said in [
        "main wants to run, and leave it running",
        "after this turn ends, for 8 hours at most",
        "only dist/ (ignored by Git)",
        "yes: the internet and whatever listens on this machine",
        "left running",
    ] {
        let said_so =
            text.contains(said) || said.starts_with("for the") && text.contains("left running");
        assert!(said_so, "{said:?} not in\n{text}");
    }
    assert!(!text.contains("reaches"), "{text}");
    let draft = reader.boxed.draft();
    assert_eq!(draft.map(|draft| draft.row(&asks[0])), Some(Some(Row::No)));
}
