use super::*;

fn models() -> Models {
    let known = |id: &str, window, efforts| Known {
        id: id.into(),
        window,
        efforts,
        ..Known::default()
    };
    Models {
        header: "models".into(),
        groups: Vec::new(),
        whole: false,
        allowed: Vec::new(),
        removed: Vec::new(),
        starts: Default::default(),
        own: Default::default(),
        all: vec![
            known("big-one", Some(1_050_000), Efforts::Takes(&["low", "high"])),
            known("small", Some(128_000), Efforts::Takes(&[])),
            known("new", None, Efforts::Unknown),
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
fn a_row_says_what_efforts_a_model_takes() {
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
                "1.05M window · low to high · now high",
                "in use"
            ),
            row("/model small", "small", "128k window · no effort", ""),
            row("/model new", "new", "window not known", ""),
        ]
    );
}

#[test]
fn what_is_typed_filters_and_an_unknown_model_has_no_rows() {
    assert_eq!(shown("/model sm").len(), 1);
    assert!(shown("/model other").is_empty());
    assert!(rows(&models(), "/model other low").is_none());
    assert!(rows(&models(), "/model big-one ").is_none(), "the slider's");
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

fn chosen(id: &str, effort: Option<&str>) -> ModelChoice {
    ModelChoice {
        id: id.into(),
        effort: effort.map(str::to_owned),
    }
}

fn refused(whole: bool, id: &str, effort: Option<&str>) -> Option<String> {
    let mut models = models();
    models.whole = whole;
    let listed = models.all.iter().find(|one| one.id == id).cloned();
    refusal(&models, &listed.unwrap_or_default(), &chosen(id, effort))
}

#[test]
fn a_name_a_whole_list_lacks_is_refused_with_the_list() {
    let why = refused(true, "no-such", None).unwrap_or_default();
    assert_eq!(
        why,
        "your plan does not list no-such · it lists big-one, small, new · not set; \
         /model no-such --force uses it anyway"
    );
    // A list that may not be all there is refuses no name.
    assert_eq!(refused(false, "no-such", None), None);
    assert_eq!(refused(true, "small", None), None);
}

#[test]
fn an_effort_a_model_does_not_take_is_refused_with_its_efforts() {
    assert_eq!(refused(false, "big-one", Some("high")), None);
    let why = refused(false, "big-one", Some("max")).unwrap_or_default();
    assert_eq!(
        why,
        "big-one does not take the effort max · it takes low, high · not set; \
         /model big-one max --force sends it anyway"
    );
    let why = refused(false, "small", Some("low")).unwrap_or_default();
    assert_eq!(
        why,
        "small takes no effort · not set; /model small low --force sends it anyway"
    );
    // A model whose efforts are not known takes any word a provider names.
    for word in ["none", "minimal", "max"] {
        assert_eq!(refused(false, "new", Some(word)), None, "{word}");
    }
    let why = refused(false, "new", Some("ludicrous")).unwrap_or_default();
    assert!(
        why.contains("it takes none, minimal, low, medium, high, xhigh, max ·"),
        "{why}"
    );
}

#[test]
fn a_model_says_whether_subagents_may_use_it() {
    let mut models = models();
    assert!(hint(&models).is_some());
    models.allowed = vec!["big-one".into(), "small".into(), "new".into()];
    models.removed = vec!["new".into()];
    let marks: Vec<String> = rows(&models, "/model ")
        .map_or_else(Vec::new, |(_, rows)| rows)
        .into_iter()
        .map(|row| row.right)
        .collect();
    assert_eq!(marks, ["in use", "subagents", "removed by the project"]);
    assert_eq!(hint(&models), None);
    models.allowed = vec!["new".into()];
    assert!(
        hint(&models).is_some(),
        "what the project removed allows none"
    );
}
