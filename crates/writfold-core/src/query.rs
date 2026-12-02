//! Law U and law V over a query (#309, #310, RFC
//! 2026-12-02-kb-queries-in-ontology-terms): whether a record's value
//! holds against a literal, whether a conjunction of clauses matches, and
//! whether a scan found something. A shown row is a witness; "none" needs
//! the whole. Translated and proved (`proofs/Writfold/Query.lean`), linked
//! to `proofs/Calculus/Query.lean`. Parsing an expression, the SQL and
//! classifying raw JSON are tested IO in `writfold-kb`.

use crate::account::search;
use crate::guard::Fact;
use crate::vocab::Seen;

/// A comparison of an integer value with an integer literal.
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub enum Op {
    Eq,
    Le,
    Ge,
    Lt,
    Gt,
}

/// What a query compares a value with. A text literal is compared by the
/// caller (`same`); nothing converts between the two.
#[derive(Clone, Copy)]
pub enum Lit {
    Int(i64),
    Text,
}

/// `value op bound`, on integers (`Calculus.Op.on`).
pub fn compare(op: Op, value: i64, bound: i64) -> bool {
    match op {
        Op::Eq => value == bound,
        Op::Le => value <= bound,
        Op::Ge => value >= bound,
        Op::Lt => value < bound,
        Op::Gt => value > bound,
    }
}

/// Whether a value holds against a literal (`Calculus.holds`), with no
/// coercion: an integer is no text and a text is no integer. A text only
/// equals; `same`: whether the value's text is the literal's. An unread
/// value is not told.
pub fn holds(seen: &Seen, op: Op, lit: &Lit, same: bool) -> Fact {
    match seen {
        Seen::Unread => Fact::Unknown,
        Seen::Int(value) => match lit {
            Lit::Int(bound) => {
                if compare(op, *value, *bound) {
                    Fact::Met
                } else {
                    Fact::Unmet
                }
            }
            Lit::Text => Fact::Unmet,
        },
        Seen::Text => match lit {
            Lit::Text => match op {
                Op::Eq => {
                    if same {
                        Fact::Met
                    } else {
                        Fact::Unmet
                    }
                }
                Op::Le | Op::Ge | Op::Lt | Op::Gt => Fact::Unmet,
            },
            Lit::Int(_) => Fact::Unmet,
        },
        Seen::Bool | Seen::Null | Seen::Other => Fact::Unmet,
    }
}

/// A clause negated (`Calculus.Tri.not`): a doubt stays a doubt, so
/// `!out:owned-by` is met only when the search for a link said none.
pub fn negate(clause: Fact) -> Fact {
    match clause {
        Fact::Met => Fact::Unmet,
        Fact::Unmet => Fact::Met,
        Fact::Unknown => Fact::Unknown,
    }
}

/// A conjunction of clauses (`Calculus.matched`, `Tri.all`): one unmet
/// clause decides, then one unknown; met only when every clause is met.
pub fn matched(clauses: &[Fact]) -> Fact {
    let mut doubt = false;
    let mut index = 0;
    while index < clauses.len() {
        let clause = clauses[index];
        match clause {
            Fact::Unmet => return Fact::Unmet,
            Fact::Unknown => doubt = true,
            Fact::Met => {}
        }
        index += 1;
    }
    if doubt { Fact::Unknown } else { Fact::Met }
}

/// Whether a scan found a row (`Calculus.Scan.any`): met when a row was
/// shown, unmet only when the scan was whole and nothing in it was
/// undecided, otherwise unknown.
pub fn any(rows: usize, undecided: usize, whole: bool) -> Fact {
    search(whole && undecided == 0, rows != 0)
}

/// What a guardrail expects of a query: nothing found, or something found.
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub enum Expect {
    None,
    Some,
}

/// Whether a scan meets an expectation (`Calculus.expect`): `None` is met
/// only by a whole scan with nothing undecided and no row, `Some` by a row in
/// any universe. A doubt stays unknown, which never passes.
pub fn expect(expectation: Expect, rows: usize, undecided: usize, whole: bool) -> Fact {
    let found = any(rows, undecided, whole);
    match expectation {
        Expect::None => negate(found),
        Expect::Some => found,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPS: [Op; 5] = [Op::Eq, Op::Le, Op::Ge, Op::Lt, Op::Gt];

    #[test]
    fn an_unread_value_is_never_told() {
        for op in OPS {
            for lit in [Lit::Int(1), Lit::Text] {
                for same in [false, true] {
                    assert_eq!(holds(&Seen::Unread, op, &lit, same), Fact::Unknown);
                }
            }
        }
    }

    #[test]
    fn nothing_converts_between_text_and_integer() {
        for op in OPS {
            for same in [false, true] {
                assert_eq!(holds(&Seen::Text, op, &Lit::Int(250), same), Fact::Unmet);
                assert_eq!(holds(&Seen::Int(250), op, &Lit::Text, same), Fact::Unmet);
            }
        }
        for seen in [Seen::Bool, Seen::Null, Seen::Other] {
            for op in OPS {
                assert_eq!(holds(&seen, op, &Lit::Int(0), true), Fact::Unmet);
                assert_eq!(holds(&seen, op, &Lit::Text, true), Fact::Unmet);
            }
        }
    }

    #[test]
    fn integers_compare_and_text_only_equals() {
        let at = |op, bound| holds(&Seen::Int(250), op, &Lit::Int(bound), false);
        assert_eq!(at(Op::Le, 250), Fact::Met);
        assert_eq!(at(Op::Lt, 250), Fact::Unmet);
        assert_eq!(at(Op::Ge, 251), Fact::Unmet);
        assert_eq!(at(Op::Gt, 249), Fact::Met);
        assert_eq!(at(Op::Eq, 250), Fact::Met);
        assert_eq!(at(Op::Eq, 249), Fact::Unmet);
        let text = |op, same| holds(&Seen::Text, op, &Lit::Text, same);
        assert_eq!(text(Op::Eq, true), Fact::Met);
        assert_eq!(text(Op::Eq, false), Fact::Unmet);
        for op in [Op::Le, Op::Ge, Op::Lt, Op::Gt] {
            assert_eq!(text(op, true), Fact::Unmet);
        }
    }

    #[test]
    fn a_doubt_stays_a_doubt_under_negation() {
        assert_eq!(negate(Fact::Met), Fact::Unmet);
        assert_eq!(negate(Fact::Unmet), Fact::Met);
        assert_eq!(negate(Fact::Unknown), Fact::Unknown);
        for fact in [Fact::Met, Fact::Unmet, Fact::Unknown] {
            assert_eq!(negate(negate(fact)), fact);
        }
    }

    #[test]
    fn a_conjunction_is_decided_by_a_miss_then_a_doubt() {
        use Fact::*;
        assert_eq!(matched(&[]), Met);
        assert_eq!(matched(&[Met, Met]), Met);
        assert_eq!(matched(&[Met, Unknown, Met]), Unknown);
        assert_eq!(matched(&[Unknown, Unmet]), Unmet);
        assert_eq!(matched(&[Unmet, Unknown]), Unmet);
        assert_eq!(matched(&[Unknown, Met, Unknown]), Unknown);
    }

    #[test]
    fn none_needs_a_whole_scan_with_nothing_undecided() {
        assert_eq!(any(0, 0, true), Fact::Unmet);
        assert_eq!(any(0, 0, false), Fact::Unknown);
        assert_eq!(any(0, 2, true), Fact::Unknown);
        assert_eq!(any(0, 2, false), Fact::Unknown);
        for (undecided, whole) in [(0, true), (3, true), (0, false), (3, false)] {
            assert_eq!(any(1, undecided, whole), Fact::Met);
        }
    }

    #[test]
    fn an_expectation_passes_only_on_proof() {
        let none = |rows, undecided, whole| expect(Expect::None, rows, undecided, whole);
        let some = |rows, undecided, whole| expect(Expect::Some, rows, undecided, whole);
        assert_eq!(none(0, 0, true), Fact::Met);
        assert_eq!(none(0, 0, false), Fact::Unknown);
        assert_eq!(none(0, 2, true), Fact::Unknown);
        assert_eq!(some(0, 0, false), Fact::Unknown);
        assert_eq!(some(0, 0, true), Fact::Unmet);
        for (undecided, whole) in [(0, true), (3, true), (0, false), (3, false)] {
            assert_eq!(none(1, undecided, whole), Fact::Unmet);
            assert_eq!(some(1, undecided, whole), Fact::Met);
        }
    }
}
