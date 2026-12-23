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
        (by_browser(true), "marked opened"),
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
}

fn by_browser(whole: bool) -> Sent {
    Sent::Browser {
        address: "https://github.com/writfold-dev/writfold/issues/new?title=x".into(),
        whole,
    }
}

#[test]
fn an_address_without_the_text_says_where_the_text_is() {
    let rows = |whole| said("3fa9", "search: x", by_browser(whole)).rows.join("\n");
    assert!(rows(false).contains("copy it from writfold kb reports show 3fa9 --posted"));
    assert!(!rows(true).contains("copy it"));
}

/// What may have reached the tracker is never told as not sent.
#[test]
fn what_is_not_known_is_told_as_not_known() {
    let unsure = said(
        "3fa9",
        "search: x",
        Sent::Unconfirmed {
            issue: None,
            why: "gh did not answer in a minute".into(),
        },
    );
    assert_eq!(unsure.head, "Report(not confirmed 3fa9)");
    let rows = unsure.rows.join("\n");
    assert!(rows.contains("not confirmed: gh did not answer"), "{rows}");
    assert!(!rows.contains("nothing was posted"), "{rows}");
    let waits = looked(
        "3fa9",
        Settled::NotYet {
            why: "no list".into(),
        },
    );
    assert!(waits.rows.join("\n").contains("not found yet: no list"));
}

#[test]
fn an_issue_that_reads_otherwise_says_what_to_do() {
    let differs = said(
        "3fa9",
        "search: x",
        Sent::Differs {
            issue: "https://github.com/writfold-dev/writfold/issues/7".into(),
        },
    );
    assert_eq!(differs.head, "Report(sent 3fa9)");
    let rows = differs.rows.join("\n");
    assert!(
        rows.contains("does not read as what you approved"),
        "{rows}"
    );
    assert!(rows.contains("edit or close the issue"), "{rows}");
    assert!(!rows.contains("/reports"), "{rows}");
}
