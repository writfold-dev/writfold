use super::*;
use crate::vocab::Up;
use alloc::vec;
use alloc::vec::Vec;

// Names: 0 workload, 1 service, 2 database, 3 depends-on, 4..6 states,
// 7 latency, 8 criticality, 9..11 words.
fn harbor() -> Vocabulary {
    Vocabulary {
        kinds: vec![
            Kind {
                name: 0,
                parent: None,
                lifecycle: None,
                fields: vec![],
            },
            Kind {
                name: 1,
                parent: Some(0),
                lifecycle: Some(1),
                fields: vec![
                    Field {
                        key: 7,
                        shape: Shape::Int(Some(0), None),
                        words: vec![],
                    },
                    Field {
                        key: 8,
                        shape: Shape::OneOf,
                        words: vec![9, 10, 11],
                    },
                ],
            },
            Kind {
                name: 2,
                parent: None,
                lifecycle: None,
                fields: vec![],
            },
        ],
        relations: vec![Relation {
            name: 3,
            src: Some(vec![1]),
            dst: Some(vec![0, 2]),
            lifecycle: None,
        }],
        lifecycles: vec![Lifecycle {
            name: 1,
            states: vec![4, 5, 6],
            edges: vec![(4, 5), (5, 6)],
            past: vec![],
            finals: vec![6],
            needs: vec![],
        }],
        kinds_whole: true,
        relations_whole: true,
        lifecycles_whole: true,
    }
}

#[test]
fn the_harbor_is_well_formed() {
    let v = harbor();
    assert_eq!(check(&v), Vec::<Fault>::new());
    let all = v.kinds_whole && v.relations_whole && v.lifecycles_whole;
    assert_eq!(well_formed(all, false), Fact::Met);
    assert_eq!(well_formed(false, false), Fact::Unknown);
    assert_eq!(well_formed(false, true), Fact::Unmet);
    assert_eq!(well_formed(true, true), Fact::Unmet);
}

#[test]
fn hiding_a_directory_adds_no_fault() {
    let mut v = harbor();
    v.kinds[1].parent = Some(42);
    v.kinds_whole = false;
    assert_eq!(check(&v), Vec::<Fault>::new());
    let mut v = harbor();
    v.kinds[1].lifecycle = Some(40);
    v.lifecycles_whole = false;
    assert_eq!(check(&v), Vec::<Fault>::new());
    let mut v = harbor();
    v.relations[0].dst = Some(vec![99]);
    v.kinds_whole = false;
    assert_eq!(check(&v), Vec::<Fault>::new());
}

#[test]
fn each_kind_clause_is_reported() {
    let mut v = harbor();
    v.kinds[1].parent = Some(42);
    assert_eq!(
        check(&v),
        vec![Fault::ChainBroken(1), Fault::ParentUndeclared(1, 42)]
    );
    let mut v = harbor();
    v.kinds[0].parent = Some(1);
    assert_eq!(
        check(&v),
        vec![Fault::ChainBroken(0), Fault::ChainBroken(1)]
    );
    let mut v = harbor();
    v.kinds[2].name = 0;
    assert_eq!(
        check(&v),
        vec![
            Fault::KindTwice(0),
            Fault::KindTwice(0),
            Fault::EndUndeclared(3, 2)
        ]
    );
    let mut v = harbor();
    v.kinds[1].lifecycle = Some(40);
    assert_eq!(check(&v), vec![Fault::KindLifeUndeclared(1, 40)]);
    let mut v = harbor();
    v.kinds[0].lifecycle = Some(40);
    v.lifecycles.push(Lifecycle {
        name: 40,
        states: vec![4],
        edges: vec![],
        past: vec![],
        finals: vec![],
        needs: vec![],
    });
    assert_eq!(check(&v), vec![Fault::LifeConflict(1, 0)]);
    let mut v = harbor();
    v.kinds[1].fields[0].shape = Shape::Int(Some(5), Some(4));
    v.kinds[1].fields[1].words = vec![9, 9];
    assert_eq!(
        check(&v),
        vec![
            Fault::BoundsInverted(1, 7),
            Fault::EnumTwice(1, 8, 9),
            Fault::EnumTwice(1, 8, 9)
        ]
    );
    let mut v = harbor();
    v.kinds[1].fields[1].words = vec![];
    v.kinds[1].fields[0].key = 8;
    assert_eq!(
        check(&v),
        vec![
            Fault::KeyTwice(1, 8),
            Fault::EnumEmpty(1, 8),
            Fault::KeyTwice(1, 8),
            Fault::EnumEmpty(1, 8)
        ]
    );
}

#[test]
fn each_relation_and_lifecycle_clause_is_reported() {
    let mut v = harbor();
    v.relations[0].src = Some(vec![]);
    v.relations[0].dst = Some(vec![2, 2, 30]);
    v.relations[0].lifecycle = Some(31);
    assert_eq!(
        check(&v),
        vec![
            Fault::EndEmpty(3),
            Fault::RelationLifeUndeclared(3, 31),
            Fault::EndTwice(3, 2),
            Fault::EndTwice(3, 2),
            Fault::EndUndeclared(3, 30),
        ]
    );
    let mut v = harbor();
    let l = &mut v.lifecycles[0];
    l.states = vec![4, 5, 6, 4];
    l.edges = vec![(4, 5), (5, 6), (6, 4), (4, 4), (4, 50), (4, 5)];
    l.finals = vec![6, 6, 51];
    l.needs = vec![(5, 4)];
    assert_eq!(
        check(&v),
        vec![
            Fault::StateTwice(1, 4),
            Fault::StateTwice(1, 4),
            Fault::EdgeTwice(1, 4, 5),
            Fault::EdgeFromFinal(1, 6, 4),
            Fault::EdgeUndeclared(1, 4, 50),
            Fault::EdgeTwice(1, 4, 5),
            Fault::EdgeSelf(1, 4),
            Fault::EdgeSelf(1, 4),
            Fault::EdgeSelf(1, 4),
            Fault::EdgeSelf(1, 4),
            Fault::FinalTwice(1, 6),
            Fault::FinalTwice(1, 6),
            Fault::FinalUndeclared(1, 51),
            Fault::NeedsNotEdge(1, 5, 4),
        ]
    );
    let mut v = harbor();
    v.lifecycles[0].states = vec![];
    v.lifecycles[0].edges = vec![];
    v.lifecycles[0].finals = vec![];
    v.lifecycles.push(Lifecycle {
        name: 1,
        states: vec![4],
        edges: vec![],
        past: vec![],
        finals: vec![],
        needs: vec![],
    });
    v.relations.push(Relation {
        name: 3,
        src: None,
        dst: None,
        lifecycle: None,
    });
    assert_eq!(
        check(&v),
        vec![
            Fault::RelationTwice(3),
            Fault::RelationTwice(3),
            Fault::LifecycleTwice(1),
            Fault::StatesEmpty(1),
            Fault::LifecycleTwice(1),
            // the second lifecycle of the name has states; the first witnesses it
            Fault::StatesEmpty(1),
        ]
    );
}

#[test]
fn a_climb_passes_its_kinds_and_stops_in_a_loop() {
    let v = harbor();
    assert_eq!(climb(&v, 1, 0), (true, true));
    assert_eq!(climb(&v, 1, 2), (false, true));
    assert_eq!(climb(&v, 9, 9), (true, false));
    assert!(matches!(up(&v, 1), Up::Parent(0)) && matches!(up(&v, 9), Up::Unread));
    let mut v = harbor();
    v.kinds[0].parent = Some(1);
    assert_eq!(climb(&v, 1, 0), (true, false));
}
