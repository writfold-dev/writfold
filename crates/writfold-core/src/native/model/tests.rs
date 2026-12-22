use super::*;
use alloc::{vec, vec::Vec};

const ALL: Efforts = Efforts {
    unset: true,
    off: true,
    minimal: true,
    low: true,
    medium: true,
    high: true,
    xhigh: true,
    max: true,
};
const NO: Efforts = Efforts {
    unset: false,
    off: false,
    minimal: false,
    low: false,
    medium: false,
    high: false,
    xhigh: false,
    max: false,
};
const LOW: Efforts = Efforts { low: true, ..NO };
const MEDIUM_HIGH: Efforts = Efforts {
    medium: true,
    high: true,
    ..NO
};

const WORDS: [Effort; 7] = [
    Effort::Off,
    Effort::Minimal,
    Effort::Low,
    Effort::Medium,
    Effort::High,
    Effort::Xhigh,
    Effort::Max,
];

/// The session's model is 1; 2 is capped to `low`, 3 is not capped.
const LIST: [Row; 2] = [
    Row {
        model: 2,
        efforts: LOW,
    },
    Row {
        model: 3,
        efforts: ALL,
    },
];

fn session(effort: Stated) -> Session {
    Session {
        model: 1,
        effort,
        takes: ALL,
    }
}

fn ask(model: Option<u64>, effort: Option<Stated>) -> Request {
    Request { model, effort }
}

const NOTHING: Request = Request {
    model: None,
    effort: None,
};

fn given(model: u64, effort: Sent, source: Source) -> Chosen {
    Chosen::Use {
        model,
        effort,
        source,
        dropped_model: false,
        dropped_effort: false,
    }
}

fn refusal(why: Unallowed) -> Chosen {
    Chosen::Refused {
        why,
        session: ALL,
        others: LIST.to_vec(),
    }
}

#[test]
fn the_most_specific_name_wins() {
    let s = session(Stated::Unset);
    let both = |spawn, profile| choose(ask(spawn, None), ask(profile, None), s, &LIST, false);
    assert_eq!(
        both(Some(3), Some(2)),
        given(3, Sent::Session, Source::Spawn)
    );
    // 2 is capped, so a session that states no effort gives its least word.
    assert_eq!(
        both(None, Some(2)),
        given(2, Sent::Word(Effort::Low), Source::Profile)
    );
    assert_eq!(both(None, None), given(1, Sent::Session, Source::Session));
    // The session's own model needs no row.
    assert_eq!(both(Some(1), None), given(1, Sent::Session, Source::Spawn));
}

#[test]
fn a_spawn_name_outside_the_list_is_refused_and_never_replaced() {
    for strict in [false, true] {
        for profile in [None, Some(2), Some(9)] {
            let chosen = choose(
                ask(Some(9), None),
                ask(profile, None),
                session(Stated::Unset),
                &LIST,
                strict,
            );
            assert_eq!(chosen, refusal(Unallowed::SpawnModel));
        }
    }
}

#[test]
fn a_profile_name_outside_the_list_gives_the_sessions_choice_unless_strict() {
    let s = session(Stated::Word(Effort::High));
    let profile = ask(Some(9), Some(Stated::Word(Effort::Low)));
    assert_eq!(
        choose(NOTHING, profile, s, &LIST, false),
        Chosen::Use {
            model: 1,
            effort: Sent::Session,
            source: Source::Session,
            dropped_model: true,
            dropped_effort: false,
        }
    );
    assert_eq!(
        choose(NOTHING, profile, s, &LIST, true),
        refusal(Unallowed::ProfileModel)
    );
    // A spawn that names a model is not stopped by the profile's name.
    assert_eq!(
        choose(ask(Some(3), None), profile, s, &LIST, true),
        given(3, Sent::Session, Source::Spawn)
    );
}

#[test]
fn a_named_effort_is_taken_only_where_the_row_allows_it() {
    let s = session(Stated::Unset);
    let low = Some(Stated::Word(Effort::Low));
    let max = Some(Stated::Word(Effort::Max));
    assert_eq!(
        choose(ask(Some(2), low), NOTHING, s, &LIST, false),
        given(2, Sent::Word(Effort::Low), Source::Spawn)
    );
    for bad in [max, Some(Stated::Unset), Some(Stated::Other)] {
        assert_eq!(
            choose(ask(Some(2), bad), NOTHING, s, &LIST, false),
            refusal(Unallowed::SpawnEffort)
        );
    }
    // The spawn's effort over the profile's, on the profile's model.
    assert_eq!(
        choose(ask(None, low), ask(Some(3), max), s, &LIST, false),
        given(3, Sent::Word(Effort::Low), Source::Profile)
    );
    // A profile's effort outside the row is not used, and said. The row
    // allows no unstated effort, so its least word stands in.
    assert_eq!(
        choose(NOTHING, ask(Some(2), max), s, &LIST, false),
        Chosen::Use {
            model: 2,
            effort: Sent::Word(Effort::Low),
            source: Source::Profile,
            dropped_model: false,
            dropped_effort: true,
        }
    );
    assert_eq!(
        choose(NOTHING, ask(Some(2), max), s, &LIST, true),
        refusal(Unallowed::ProfileEffort)
    );
}

#[test]
fn a_profiles_effort_goes_with_the_profiles_model_only() {
    let s = session(Stated::Unset);
    let profile = ask(Some(2), Some(Stated::Word(Effort::Low)));
    assert_eq!(
        choose(ask(Some(3), None), profile, s, &LIST, true),
        given(3, Sent::Session, Source::Spawn)
    );
    // A profile with an effort and no model states it for whichever runs.
    let effort_only = ask(None, Some(Stated::Word(Effort::Low)));
    assert_eq!(
        choose(ask(Some(3), None), effort_only, s, &LIST, false),
        given(3, Sent::Word(Effort::Low), Source::Spawn)
    );
}

#[test]
fn an_unnamed_effort_stays_inside_the_cap() {
    let inherit = |effort, model| {
        choose(
            ask(Some(model), None),
            NOTHING,
            session(effort),
            &LIST,
            false,
        )
    };
    let medium = Stated::Word(Effort::Medium);
    // The session's own model keeps the session's effort.
    assert_eq!(inherit(medium, 1), given(1, Sent::Session, Source::Spawn));
    // Another model keeps it where allowed.
    assert_eq!(inherit(medium, 3), given(3, Sent::Session, Source::Spawn));
    // Else the least the capped row names.
    assert_eq!(
        inherit(medium, 2),
        given(2, Sent::Word(Effort::Low), Source::Spawn)
    );
    // Else none stated, where the row allows that.
    assert_eq!(
        inherit(Stated::Other, 3),
        given(3, Sent::Unset, Source::Spawn)
    );
}

#[test]
fn a_cap_on_the_sessions_model_binds_a_named_effort() {
    let capped = [Row {
        model: 1,
        efforts: LOW,
    }];
    let s = session(Stated::Word(Effort::Max));
    assert_eq!(
        choose(
            ask(None, Some(Stated::Word(Effort::High))),
            NOTHING,
            s,
            &capped,
            false
        ),
        Chosen::Refused {
            why: Unallowed::SpawnEffort,
            session: LOW,
            others: Vec::new(),
        }
    );
    assert_eq!(
        choose(NOTHING, NOTHING, s, &capped, false),
        given(1, Sent::Session, Source::Session)
    );
}

fn lists() -> Vec<Vec<Row>> {
    let rows = [NO, LOW, MEDIUM_HIGH, ALL]
        .into_iter()
        .flat_map(|efforts| (1..=3).map(move |model| Row { model, efforts }))
        .collect::<Vec<_>>();
    let mut lists = vec![Vec::new()];
    for first in &rows {
        lists.push(vec![*first]);
        for second in &rows {
            lists.push(vec![*first, *second]);
        }
    }
    lists
}

/// Every model and effort `session` may give from `list`.
fn given_by(session: Session, list: &[Row]) -> Vec<(u64, Stated)> {
    let mut all = vec![Stated::Unset];
    all.extend(WORDS.map(Stated::Word));
    let mut out = Vec::new();
    for model in 0..5 {
        if let Some(efforts) = usable(session, list, model) {
            out.extend(
                all.iter()
                    .filter(|stated| takes(efforts, **stated))
                    .map(|stated| (model, *stated)),
            );
        }
    }
    out
}

#[test]
fn a_projects_list_never_widens() {
    let s = Session {
        model: 1,
        effort: Stated::Unset,
        takes: MEDIUM_HIGH,
    };
    let lists = lists();
    for operator in &lists {
        let before = given_by(s, operator);
        assert_eq!(narrow(operator, None, 1), *operator);
        for project in &lists {
            let after = narrow(operator, Some(project), 1);
            for one in given_by(s, &after) {
                assert!(before.contains(&one), "{operator:?} {project:?} {one:?}");
            }
        }
    }
}

#[test]
fn a_refusal_names_every_allowed_model_and_no_other() {
    let s = session(Stated::Unset);
    for list in lists() {
        let Chosen::Refused {
            session: mine,
            others,
            ..
        } = choose(ask(Some(9), None), NOTHING, s, &list, false)
        else {
            unreachable!("9 is in no list")
        };
        assert_eq!(Some(mine), usable(s, &list, 1));
        for model in 0..5 {
            let named = others.iter().find(|row| row.model == model);
            if model == 1 {
                assert_eq!(named, None);
            } else {
                assert_eq!(named.map(|row| row.efforts), usable(s, &list, model));
            }
        }
    }
}

#[test]
fn a_projects_list_is_met_with_the_operators() {
    let project = [
        Row {
            model: 3,
            efforts: MEDIUM_HIGH,
        },
        Row {
            model: 4,
            efforts: ALL,
        },
    ];
    // 2 is left out, 3 keeps what both allow, 4 is not the operator's.
    assert_eq!(
        narrow(&LIST, Some(&project), 1),
        [Row {
            model: 3,
            efforts: MEDIUM_HIGH,
        }]
    );
    // The session's model is not the project's to remove.
    assert_eq!(narrow(&LIST, Some(&[]), 2), [LIST[0]]);
}

#[test]
fn the_least_effort_stands_in() {
    let mut above = NO;
    let mut highest_first = WORDS;
    highest_first.reverse();
    assert_eq!(least(above), Sent::Unset);
    for word in highest_first {
        match word {
            Effort::Off => above.off = true,
            Effort::Minimal => above.minimal = true,
            Effort::Low => above.low = true,
            Effort::Medium => above.medium = true,
            Effort::High => above.high = true,
            Effort::Xhigh => above.xhigh = true,
            Effort::Max => above.max = true,
        }
        assert_eq!(least(above), Sent::Word(word));
        assert!(open(above));
        // A set of this one word alone is open too.
        let row = [Row {
            model: 2,
            efforts: above,
        }];
        assert_eq!(usable(session(Stated::Unset), &row, 2), Some(above));
    }
    let max = Efforts { max: true, ..NO };
    assert!(open(max));
    assert!(!open(NO));
}

#[test]
fn a_spawn_may_ask_for_no_stated_effort() {
    let s = session(Stated::Word(Effort::High));
    assert_eq!(
        choose(ask(Some(3), Some(Stated::Unset)), NOTHING, s, &LIST, false),
        given(3, Sent::Unset, Source::Spawn)
    );
}
