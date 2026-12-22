//! The laws over concrete lists: a day's setup, and every small list.
use super::*;
use alloc::vec;

fn file(dir: usize, name: Name, id: usize, size: usize) -> Candidate {
    Candidate {
        dir,
        name,
        place: Place::Project,
        file: id,
        inside: true,
        home: true,
        own: true,
        text: true,
        size,
    }
}

#[test]
fn the_nearest_files_are_taken_and_the_rest_named() {
    let above = Candidate {
        place: Place::Above,
        ..file(2, Name::Agents, 2, 30)
    };
    let all = [
        file(0, Name::Agents, 0, 40),
        file(0, Name::Claude, 1, 10),
        file(1, Name::Claude, 3, 50),
        above,
        file(3, Name::Agents, 4, 10),
    ];
    assert_eq!(
        plan(&all, 50, 100),
        vec![
            Verdict::Load,
            Verdict::Beside,
            Verdict::Load,
            Verdict::Full,
            Verdict::Load
        ]
    );
}

#[test]
fn a_link_to_the_same_file_loads_once() {
    let all = [
        file(0, Name::Agents, 7, 5),
        file(0, Name::Claude, 7, 5),
        file(1, Name::Agents, 7, 5),
    ];
    assert_eq!(
        plan(&all, 10, 100),
        vec![Verdict::Load, Verdict::Same, Verdict::Same]
    );
}

#[test]
fn a_file_above_the_tree_must_be_the_operators_alone() {
    let above = Candidate {
        place: Place::Above,
        inside: false,
        ..file(0, Name::Agents, 0, 1)
    };
    let one = |c: Candidate| plan(&[c], 10, 10);
    assert_eq!(one(above), vec![Verdict::Load]);
    assert_eq!(
        one(Candidate {
            own: false,
            ..above
        }),
        vec![Verdict::Foreign]
    );
    assert_eq!(
        one(Candidate {
            home: false,
            ..above
        }),
        vec![Verdict::Foreign]
    );
    let config = Candidate {
        place: Place::Config,
        home: false,
        ..above
    };
    assert_eq!(one(config), vec![Verdict::Load]);
    assert_eq!(
        one(Candidate {
            own: false,
            ..config
        }),
        vec![Verdict::Foreign]
    );
}

#[test]
fn a_file_is_never_cut_to_fit() {
    let one = |c: Candidate| plan(&[c], 10, 8);
    let c = file(0, Name::Agents, 0, 8);
    assert_eq!(one(c), vec![Verdict::Load]);
    assert_eq!(one(Candidate { size: 9, ..c }), vec![Verdict::Full]);
    assert_eq!(one(Candidate { size: 11, ..c }), vec![Verdict::Large]);
    assert_eq!(
        one(Candidate { text: false, ..c }),
        vec![Verdict::Unreadable]
    );
    assert_eq!(
        one(Candidate { inside: false, ..c }),
        vec![Verdict::Outside]
    );
}

fn every_list(rows: &mut Vec<Candidate>, left: usize, check: &mut impl FnMut(&[Candidate])) {
    check(rows);
    if left == 0 {
        return;
    }
    for dir in 0..2 {
        for name in [Name::Agents, Name::Claude] {
            for id in 0..2 {
                for size in [1, 3, 5] {
                    rows.push(file(dir, name, id, size));
                    every_list(rows, left - 1, check);
                    rows.pop();
                }
            }
        }
    }
}

#[test]
fn the_laws_hold_for_every_small_list() {
    let mut lists = 0;
    every_list(&mut Vec::new(), 3, &mut |all| {
        lists += 1;
        let said = plan(all, 4, 6);
        assert_eq!(said.len(), all.len());
        let mut took: Vec<Candidate> = Vec::new();
        for (c, verdict) in all.iter().zip(&said) {
            let held: usize = took.iter().map(|t| t.size).sum();
            if *verdict == Verdict::Full {
                assert!(held + c.size > 6, "{all:?}");
            }
            if *verdict == Verdict::Load {
                assert!(held + c.size <= 6 && c.size <= 4, "{all:?}");
                assert!(took.iter().all(|t| t.file != c.file), "{all:?}");
                assert!(
                    c.name == Name::Agents
                        || !all.iter().any(|a| a.dir == c.dir && a.name == Name::Agents),
                    "{all:?}"
                );
                took.push(*c);
            }
        }
    });
    assert_eq!(lists, 1 + 24 + 24 * 24 + 24 * 24 * 24);
}
