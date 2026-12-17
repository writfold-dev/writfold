use super::{Authority, Basis, Contract, Decision, Fact, Range, Stop, admit, contract, extent};
use Decision::{Ask, Deny, Pass};
use Fact::{Met, Unknown, Unmet};

fn assignments<const N: usize>(mut run: impl FnMut([Fact; N])) {
    let mut row = [Met; N];
    loop {
        run(row);
        let mut carry = true;
        for cell in &mut row {
            *cell = match cell {
                Met => Unmet,
                Unmet => Unknown,
                Unknown => Met,
            };
            carry = *cell == Met;
            if !carry {
                break;
            }
        }
        if !carry {
            break;
        }
    }
}

#[test]
fn all_59049_binding_inventories() {
    assignments(|row| {
        let [
            invocation,
            closure,
            package,
            profile,
            attempt,
            subject,
            request,
            reply,
            input_shape,
            output_shape,
        ] = row;
        let c = Contract {
            invocation,
            closure,
            package,
            profile,
            attempt,
            subject,
            request,
            reply,
            input_shape,
            output_shape,
        };
        let expected = if row.contains(&Unmet) {
            Unmet
        } else if row.contains(&Unknown) {
            Unknown
        } else {
            Met
        };
        assert_eq!(contract(&c), expected, "{c:?}");
    });
}

#[test]
fn every_pair_of_closed_sites_and_prerequisites() {
    let sites = [
        (Basis::Undecided, Deny),
        (Basis::Judged(Deny), Deny),
        (Basis::Judged(Ask), Ask),
        (Basis::Judged(Pass), Pass),
        (Basis::NoMatch, Pass),
        (Basis::NoRules, Pass),
    ];
    assignments(|row| {
        let [live, decoded, granted, covered, contained, active] = row;
        for (delivery, d) in sites {
            for (rules, r) in sites {
                let a = Authority {
                    live,
                    decoded,
                    granted,
                    covered,
                    contained,
                    active,
                    delivery,
                    rules,
                };
                for call in [None, Some(usize::MAX)] {
                    for answer in [None, Some(0), Some(usize::MAX)] {
                        let expected =
                            if row != [Met; 6] || call.is_none() || [d, r].contains(&Deny) {
                                Deny
                            } else if [d, r].contains(&Ask) && answer != call {
                                Ask
                            } else {
                                Pass
                            };
                        assert_eq!(
                            admit(&a, call, answer),
                            expected,
                            "{a:?} {call:?} {answer:?}"
                        );
                    }
                }
            }
        }
    });
}

#[test]
fn exact_half_open_projection_or_no_text() {
    let source = b"a\r\n50\n\xff";
    for begin in 0..=source.len() {
        for end in begin..=source.len() {
            for stop in [Stop::Eof, Stop::Lines, Stop::Bytes] {
                let w = Range { begin, end, stop };
                let text = &source[begin..end];
                assert!(extent(source, w, Some(w), source.len(), text));
                assert!(!extent(source, w, None, source.len(), text));
                assert!(!extent(source, w, Some(w), usize::MAX, text));
                for bad in [
                    Range {
                        begin: usize::MAX,
                        ..w
                    },
                    Range {
                        end: usize::MAX,
                        ..w
                    },
                ] {
                    assert!(!extent(source, w, Some(bad), source.len(), text));
                    assert!(!extent(source, bad, Some(bad), source.len(), text));
                }
                let other = if stop == Stop::Eof {
                    Stop::Bytes
                } else {
                    Stop::Eof
                };
                let wrong = Range { stop: other, ..w };
                assert!(!extent(source, w, Some(wrong), source.len(), text));
                for index in 0..text.len() {
                    let mut changed = text.to_vec();
                    changed[index] ^= 1;
                    assert!(!extent(source, w, Some(w), source.len(), &changed));
                }
            }
        }
    }
    let empty = Range {
        begin: 0,
        end: 0,
        stop: Stop::Eof,
    };
    assert!(extent(b"", empty, Some(empty), 0, b""));
    assert!(!extent(b"", empty, None, 0, b""));
}
