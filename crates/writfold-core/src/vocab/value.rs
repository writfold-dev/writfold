//! Law V over a value that may be null, a list's items and a relation's
//! pairs (#938): `Calculus.valued`, `each` and `paired`.
use super::{Seen, Shape, typed};
use crate::guard::Fact;

/// Whether a value fits a field that may say `null` is allowed
/// (`Calculus.valued`): `null` fits exactly when it is, and every other
/// value is `typed`.
pub fn valued(nullable: bool, shape: &Shape, seen: &Seen, among: bool) -> Fact {
    match seen {
        Seen::Null => {
            if nullable {
                Fact::Met
            } else {
                Fact::Unmet
            }
        }
        Seen::Text | Seen::Int(_) | Seen::Bool | Seen::Other | Seen::Unread => {
            typed(shape, seen, among)
        }
    }
}

/// Whether a list's items fit (`Calculus.each`). `list`: is the value a
/// list at all. One bad item decides, whatever else was not read; an
/// empty list fits.
pub fn each(list: bool, items: &[Fact]) -> Fact {
    if !list {
        return Fact::Unmet;
    }
    let mut unread = false;
    let mut index = 0;
    while index < items.len() {
        match items[index] {
            Fact::Unmet => return Fact::Unmet,
            Fact::Unknown => unread = true,
            Fact::Met => {}
        }
        index += 1;
    }
    if unread { Fact::Unknown } else { Fact::Met }
}

/// Whether a link's two ends fit one of a relation's pairs
/// (`Calculus.paired`). Each pair holds whether the `from` kind and the
/// `to` kind are under its two kinds. Met when some pair takes both;
/// unmet when every pair has a side that is `Unmet`, so no pairs is
/// unmet; else not told.
pub fn paired(pairs: &[(Fact, Fact)]) -> Fact {
    let mut open = false;
    let mut index = 0;
    while index < pairs.len() {
        let (from, to) = pairs[index];
        match from {
            Fact::Met => match to {
                Fact::Met => return Fact::Met,
                Fact::Unknown => open = true,
                Fact::Unmet => {}
            },
            Fact::Unknown => match to {
                Fact::Met | Fact::Unknown => open = true,
                Fact::Unmet => {}
            },
            Fact::Unmet => {}
        }
        index += 1;
    }
    if open { Fact::Unknown } else { Fact::Unmet }
}
