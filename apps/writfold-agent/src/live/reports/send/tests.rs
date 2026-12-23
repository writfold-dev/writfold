use super::*;

#[test]
fn what_came_of_a_send_is_said_as_it_was() {
    let at = "https://github.com/writfold-dev/writfold/issues/7";
    let of = |sent| said("3fa9", "search: x", sent);
    let posted = of(Sent::Posted { issue: at.into() });
    assert_eq!(posted.head, "Report(sent 3fa9)");
    assert_eq!(posted.rows[..2], ["search: x".to_owned(), at.to_owned()]);
    for (sent, holds) in [
        (Sent::Known { issue: at.into() }, at),
        (Sent::Browser { address: at.into() }, "marked opened"),
        (Sent::Not(Verdict::Ask), "changed since you read it"),
        (
            Sent::Failed {
                why: "gh exited 1".into(),
            },
            "gh exited 1",
        ),
    ] {
        let told = of(sent);
        assert_eq!(told.head, "Report(not sent 3fa9)");
        assert!(told.rows.join("\n").contains(holds), "{:?}", told.rows);
        assert!(told.rows.join("\n").contains("nothing was posted"));
    }
    let unsure = of(Sent::Unconfirmed {
        issue: at.into(),
        why: "it could not be read back".into(),
    });
    assert!(
        unsure
            .rows
            .iter()
            .any(|row| row.starts_with("not confirmed"))
    );
}
