//! The report drafts the list's golden frames show.

/// The drafts of the RFC's frame.
pub fn drafted() -> writfold_harness_view::drafts::Drafts {
    use writfold_harness_view::drafts::{Drafts, Listed};
    let one = |id: &str, when: &str, about: &str, kind: &str, title: &str| Listed {
        id: id.into(),
        when: when.into(),
        about: about.into(),
        kind: kind.into(),
        title: title.into(),
        ..Listed::default()
    };
    let settled = |id: &str, when: &str, off: &str| Listed {
        off: Some(off.into()),
        ..one(id, when, "", "", "")
    };
    let mut first = one(
        "3fa9c1d2e07b44aa",
        "22 Dec 14:02",
        "search",
        "bug",
        "A second call returns fewer rows than it says",
    );
    first.right = "twice".into();
    let mut third = one(
        "c2d90a161fd0b0c1",
        "22 Dec 11:05",
        "edit",
        "bug",
        "The tool returned an internal error",
    );
    third.right = "host".into();
    Drafts {
        header: "reports drafted here · enter reviews one · ctrl+o reads it whole · esc closes"
            .into(),
        all: vec![
            first,
            one(
                "81c07be4a9913c55",
                "22 Dec 13:40",
                "run",
                "friction",
                "A refusal's next: names a flag run does not take",
            ),
            third,
            settled("0b77e2aa5c1d9e02", "21 Dec 18:12", "sent as #1204"),
            settled(
                "55aa90c1d2e3f405",
                "21 Dec 09:30",
                "already on the tracker as #1187",
            ),
        ],
    }
}
