use super::*;

fn choice(id: &str, effort: Option<&str>) -> ModelChoice {
    ModelChoice {
        id: id.into(),
        effort: effort.map(str::to_owned),
    }
}

fn listed(id: &str, efforts: Option<&[&str]>) -> Listed {
    Listed {
        id: id.into(),
        efforts: efforts.map(|words| words.iter().map(|w| (*w).to_owned()).collect()),
        note: (id == "small").then(|| "fast, for searches".to_owned()),
    }
}

fn told() -> Told {
    Told {
        session: choice("main", Some("high")),
        operator: vec![
            listed("small", Some(&["low", "medium"])),
            listed("big", None),
        ],
        takes: vec![Takes {
            id: "small".into(),
            efforts: vec!["low".into(), "medium".into(), "high".into()],
        }],
        ..Told::default()
    }
}

fn ask<'a>(model: Option<&'a str>, effort: Option<&'a str>) -> Ask<'a> {
    Ask { model, effort }
}

fn line(told: &Told, spawn: Ask<'_>, profile: Ask<'_>) -> String {
    let picked = told.pick(&told.session, spawn, profile);
    picked.map_or_else(|why| why, |picked| picked.line())
}

#[test]
fn the_most_specific_allowed_name_wins_and_the_line_says_whose() {
    let none = Ask::default();
    let told = told();
    assert_eq!(
        line(&told, none, none),
        "model=main effort=high source=session"
    );
    assert_eq!(
        line(&told, ask(Some("small"), None), ask(Some("big"), None)),
        "model=small effort=low source=spawn"
    );
    assert_eq!(
        line(&told, none, ask(Some("small"), Some("medium"))),
        "model=small effort=medium source=profile"
    );
    // A model with no cap takes the session's effort.
    assert_eq!(
        line(&told, ask(Some("big"), None), none),
        "model=big effort=high source=spawn"
    );
}

#[test]
fn a_spawn_outside_the_list_is_refused_with_what_is_allowed() {
    let why = line(&told(), ask(Some("small-x"), None), Ask::default());
    assert_eq!(
        why,
        "✗ refused at subagent-start: the model small-x is not one you may give a child here\n  \
         allowed: main (the session's), small (low, medium), big (none, minimal, low, medium, high, xhigh, max)\n  \
         next: spawn again with one of these, or with no model to use the session's"
    );
    let why = line(&told(), ask(Some("small"), Some("high")), Ask::default());
    assert!(
        why.contains("the effort high is not one you may give small here"),
        "{why}"
    );
}

#[test]
fn a_profile_outside_the_list_runs_on_the_sessions_and_says_so() {
    let mut told = told();
    let profile = ask(Some("other"), Some("low"));
    assert_eq!(
        line(&told, Ask::default(), profile),
        "model=main effort=high source=session\n\
         profile asked for other, which you do not allow for children; running on main"
    );
    told.strict = true;
    let why = line(&told, Ask::default(), profile);
    assert!(
        why.starts_with("✗ refused at subagent-start: the profile's model other"),
        "{why}"
    );
}

#[test]
fn a_projects_list_only_removes() {
    let mut told = told();
    told.project = Some(vec![listed("big", None), listed("added", None)]);
    let names: Vec<String> = told
        .offered(&told.session)
        .into_iter()
        .map(|(id, ..)| id)
        .collect();
    assert_eq!(names, ["big"]);
    let why = line(&told, ask(Some("added"), None), Ask::default());
    assert!(why.starts_with("✗ refused"), "{why}");
}

#[test]
fn with_no_list_every_child_is_on_the_sessions_model() {
    let told = Told {
        session: choice("main", None),
        ..Told::default()
    };
    assert_eq!(told.offered(&told.session), []);
    assert_eq!(
        line(&told, Ask::default(), Ask::default()),
        "model=main effort=default source=session"
    );
    assert!(line(&told, ask(Some("small"), None), Ask::default()).starts_with("✗ refused"));
}
