use super::*;

fn models() -> Models {
    let known = |id: &str, window, efforts| Known {
        id: id.into(),
        window,
        efforts,
    };
    Models {
        header: "models".into(),
        all: vec![
            known("big-one", Some(1_050_000), &["low", "high"]),
            known("small", Some(128_000), &[]),
            known("new", None, &[]),
        ],
        used: ModelChoice {
            id: "big-one".into(),
            effort: Some("high".into()),
        },
    }
}

fn shown(typed: &str) -> Vec<(String, String, String, String)> {
    let (_, rows) = rows(&models(), typed).unwrap_or_default();
    let cells = |row: Row| (row.id, row.label, row.middle, row.right);
    rows.into_iter().map(cells).collect()
}

#[test]
fn a_model_with_efforts_opens_them_and_one_without_is_chosen() {
    let row = |id: &str, label: &str, middle: &str, right: &str| {
        (
            id.to_owned(),
            label.to_owned(),
            middle.to_owned(),
            right.to_owned(),
        )
    };
    assert_eq!(
        shown("/model "),
        [
            row(
                "/model big-one ",
                "big-one",
                "1.05M window · effort high",
                "in use"
            ),
            row("/model small", "small", "128k window", ""),
            row("/model new", "new", "window not known", ""),
        ]
    );
    assert_eq!(
        shown("/model big-one "),
        [
            row(
                "/model big-one",
                "default",
                "the model's own; no effort is sent",
                ""
            ),
            row("/model big-one low", "low", "", ""),
            row("/model big-one high", "high", "", "in use"),
        ]
    );
}

#[test]
fn what_is_typed_filters_and_an_unknown_model_has_no_rows() {
    assert_eq!(shown("/model sm").len(), 1);
    assert_eq!(shown("/model big-one h").len(), 1);
    assert!(shown("/model other").is_empty());
    assert!(rows(&models(), "/model other low").is_none());
    assert!(
        rows(&models(), "/model").is_none(),
        "that is the command's own row"
    );
}

#[test]
fn a_window_is_never_shown_larger_than_it_is() {
    for (count, want) in [
        (1_050_000, "1.05M"),
        (1_000_000, "1M"),
        (1_047_576, "1.04M"),
        (2_500_000, "2.5M"),
        (272_999, "272k"),
        (400_000, "400k"),
    ] {
        assert_eq!(tokens(count), want);
    }
}
