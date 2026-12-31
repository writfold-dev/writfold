//! What the lists of the golden frames show.
use writfold_harness_view::models::{self, Models};

pub(crate) fn two_models() -> Models {
    let model = |id: &str, window, efforts| models::Known {
        id: id.into(),
        window,
        efforts,
        ..models::Known::default()
    };
    Models {
        whole: false,
        groups: Vec::new(),
        allowed: Vec::new(),
        starts: Default::default(),
        own: Default::default(),
        removed: Vec::new(),
        header: "models · enter chooses · esc closes".into(),
        all: vec![
            model(
                "one",
                Some(1_050_000),
                models::Efforts::Takes(&["low", "high"]),
            ),
            model("two", None, models::Efforts::Unknown),
        ],
        used: writfold_harness::event::ModelChoice {
            id: "one".into(),
            effort: Some("high".into()),
        },
    }
}

/// Twelve rows, the first of them off: past what a list shows.
pub(crate) fn long() -> Vec<writfold_harness_view::list::Row> {
    let row = |n: usize| writfold_harness_view::list::Row {
        id: n.to_string(),
        label: format!("{n:>3}"),
        marks: Vec::new(),
        middle: "Restore the 5 ms default in src/config.rs".into(),
        right: "21 Dec 14:02".into(),
        off: (n == 1).then(|| "open in another terminal".to_owned()),
    };
    (1..=12).map(row).collect()
}
