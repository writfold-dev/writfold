//! The searches [`super::bad`] is built from: counts of a name among
//! names, and "some declaration witnesses this fault", each one loop.
use super::{Fault, Field, Kind, Vocabulary, differ, field_hit, kind_hit, life_hit, relation_hit};
use crate::vocab::Up;

/// How many times `x` is among `xs`.
pub fn count_id(xs: &[usize], x: usize) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < xs.len() {
        if xs[i] == x {
            n += 1;
        }
        i += 1;
    }
    n
}

/// How many times the edge `(a, b)` is among `xs`.
pub fn count_pair(xs: &[(usize, usize)], a: usize, b: usize) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < xs.len() {
        if xs[i].0 == a && xs[i].1 == b {
            n += 1;
        }
        i += 1;
    }
    n
}

/// How many fields have the key `key`.
pub fn count_keys(fields: &[Field], key: usize) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < fields.len() {
        if fields[i].key == key {
            n += 1;
        }
        i += 1;
    }
    n
}

/// How many kinds are named `name`.
pub fn count_kinds(v: &Vocabulary, name: usize) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < v.kinds.len() {
        if v.kinds[i].name == name {
            n += 1;
        }
        i += 1;
    }
    n
}

/// How many relations are named `name`.
pub fn count_relations(v: &Vocabulary, name: usize) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < v.relations.len() {
        if v.relations[i].name == name {
            n += 1;
        }
        i += 1;
    }
    n
}

/// How many lifecycles are named `name`.
pub fn count_lifes(v: &Vocabulary, name: usize) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < v.lifecycles.len() {
        if v.lifecycles[i].name == name {
            n += 1;
        }
        i += 1;
    }
    n
}

/// Some kind witnesses `f`.
pub fn kinds_any(v: &Vocabulary, f: Fault) -> bool {
    let mut i = 0;
    while i < v.kinds.len() {
        if kind_hit(v, &v.kinds[i], f) {
            return true;
        }
        i += 1;
    }
    false
}

/// Some relation witnesses `f`.
pub fn relations_any(v: &Vocabulary, f: Fault) -> bool {
    let mut i = 0;
    while i < v.relations.len() {
        if relation_hit(&v.relations[i], f) {
            return true;
        }
        i += 1;
    }
    false
}

/// Some lifecycle witnesses `f`.
pub fn lifes_any(v: &Vocabulary, f: Fault) -> bool {
    let mut i = 0;
    while i < v.lifecycles.len() {
        if life_hit(&v.lifecycles[i], f) {
            return true;
        }
        i += 1;
    }
    false
}

/// Some field witnesses `f`.
pub fn fields_any(fields: &[Field], f: Fault) -> bool {
    let mut i = 0;
    while i < fields.len() {
        if field_hit(&fields[i], f) {
            return true;
        }
        i += 1;
    }
    false
}

/// Some kind named `a`, in the chain of `k`, names a lifecycle other
/// than `life`, the one a kind named `k` names.
pub fn conflict_any(v: &Vocabulary, life: Option<usize>, k: usize, a: usize) -> bool {
    let mut i = 0;
    while i < v.kinds.len() {
        let e: &Kind = &v.kinds[i];
        if e.name == a && differ(life, e.lifecycle) && climb(v, k, a).0 {
            return true;
        }
        i += 1;
    }
    false
}

/// What the first kind named `k` says of its parent; a name no kind has
/// is unread. `Up::Parent` holds the parent's name here.
pub fn up(v: &Vocabulary, k: usize) -> Up {
    let mut i = 0;
    while i < v.kinds.len() {
        if v.kinds[i].name == k {
            return match v.kinds[i].parent {
                Some(p) => Up::Parent(p),
                None => Up::Root,
            };
        }
        i += 1;
    }
    Up::Unread
}

/// The climb from `k` up its parents, with fuel the number of kinds
/// (`Calculus.climb`): whether it passed `a`, and whether it was whole
/// (it reached a kind with no parent).
pub fn climb(v: &Vocabulary, k: usize, a: usize) -> (bool, bool) {
    let mut at = k;
    let mut fuel = v.kinds.len();
    let mut found = false;
    loop {
        if at == a {
            found = true;
        }
        if fuel == 0 {
            return (found, false);
        }
        let step = up(v, at);
        match step {
            Up::Root => return (found, true),
            Up::Unread => return (found, false),
            Up::Parent(parent) => {
                at = parent;
                fuel -= 1;
            }
        }
    }
}
