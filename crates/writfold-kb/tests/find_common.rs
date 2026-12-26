//! A word that names thousands of headings (#1533): the hits are chosen on
//! what says which record each is, and only the rows shown are asked for.
mod support;

use rusqlite::Connection;
use support::{TestResult, indexed, world};
use writfold_kb::Verb;

/// A name that is not text fails whoever reads it. The sections of the
/// files that are not shown get one: the `find` asks for none of them.
#[test]
fn only_the_headings_shown_are_asked_for() -> TestResult {
    let w = world(&[])?;
    for n in 0..80 {
        let file = w.kb.join(format!("harbor/zz-{n:02}.md"));
        std::fs::write(file, "# Note\n\n## Zebra crossing\n\nText.\n")?;
    }
    indexed(&w)?;
    let find = || Verb::Find {
        text: "zebra crossing".into(),
        filter: writfold_kb::verbs::find::Filter::default(),
        signatures: false,
    };
    let before = w.run(&w.request(find()))?;
    let changed = Connection::open(w.index()?)?.execute(
        "UPDATE sections SET name = x'00' WHERE path > 'harbor/zz-60.md' AND path < 'harbor/zzz'",
        [],
    )?;
    assert!(changed >= 19, "{changed}");
    let after = w.run(&w.request(find()))?;
    assert_eq!(after, before);
    assert!(after.0.contains("heading Zebra crossing"), "{}", after.0);
    Ok(())
}
