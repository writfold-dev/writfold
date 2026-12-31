//! What the host told of children's models, as one of every event (#975).

use writfold_harness::event::{Event, ModelChoice};

/// What `/model` chose.
pub(super) fn chose(id: &str, effort: Option<&str>) -> Event {
    Event::Model(ModelChoice {
        id: id.into(),
        effort: effort.map(str::to_owned),
    })
}

pub(super) fn told() -> writfold_harness::children::Told {
    use writfold_harness::children::{Listed, Takes, Told};
    let listed = |id: &str, efforts: Option<Vec<String>>, note: Option<&str>| Listed {
        id: id.into(),
        efforts,
        note: note.map(str::to_owned),
    };
    Told {
        session: ModelChoice {
            id: "big".into(),
            effort: Some("high".into()),
        },
        operator: vec![
            listed("small", Some(vec!["low".into()]), Some("fast")),
            listed("big", None, None),
        ],
        project: Some(vec![listed("small", None, None)]),
        strict: true,
        takes: vec![Takes {
            id: "small".into(),
            efforts: vec!["low".into(), "high".into()],
        }],
        providers: vec!["openai".into()],
        provider_names: Vec::new(),
    }
}
