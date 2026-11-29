//! Name forms for `find`'s `normalized`, `prefix` and `heading` tiers:
//! what a phrase and a record's name have in common once case and
//! punctuation are set aside. Pure; the caller reads the names.
//!
//! The prefix decision ([`query_ok`], [`starts`], [`next_from`],
//! [`prefixed`]), the row admission ([`admit`]) and when the rows are
//! [`full`] are translated and proved (`proofs/Writfold/Find.lean`,
//! `Walk.lean`), as are the context order ([`context_order`]) and the
//! neighbour lines of a strong hit ([`strong`], [`neighbours`])
//! (`proofs/Writfold/Context.lean`); [`norm`] and [`tokens`] are text
//! plumbing, tested.

use alloc::string::String;
use alloc::vec::Vec;

/// Lower-case; every run of characters that are not letters or digits
/// becomes one `-`; leading and trailing `-` removed. `Harbor_API` and
/// `harbor api` are both `harbor-api`.
pub fn norm(text: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in text.chars() {
        if c.is_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.extend(c.to_lowercase());
        } else {
            gap = true;
        }
    }
    out
}

/// The parts of a normalized name between its `-`.
pub fn tokens(normed: &str) -> Vec<&str> {
    normed.split('-').filter(|t| !t.is_empty()).collect()
}

/// Code points of each token.
fn points(tokens: &[&str]) -> Vec<Vec<u32>> {
    tokens
        .iter()
        .map(|t| t.chars().map(u32::from).collect())
        .collect()
}

/// Whether the query's tokens may match by prefix at all: two or more,
/// or one of four characters or more ([`query_ok`]).
pub fn prefix_query(query: &[&str]) -> bool {
    query_ok(&points(query))
}

/// Whether each query token is a prefix of a distinct name token, in the
/// same order, gaps allowed; `Some` with the count of name tokens left
/// unmatched. `quay work` matches `quay-worker`; `work quay` does not
/// ([`prefixed`]).
pub fn prefix_match(query: &[&str], name: &[&str]) -> Option<usize> {
    prefixed(&points(query), &points(name))
}

/// [`prefix_query`] over code points.
pub fn query_ok(query: &[Vec<u32>]) -> bool {
    query.len() >= 2 || (query.len() == 1 && query[0].len() >= 4)
}

/// Whether `word` begins with `start`.
pub fn starts(word: &[u32], start: &[u32]) -> bool {
    if start.len() > word.len() {
        return false;
    }
    let mut i = 0;
    while i < start.len() {
        if word[i] != start[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The first name token at or after `at` that begins with `q`.
pub fn next_from(name: &[Vec<u32>], q: &[u32], at: usize) -> Option<usize> {
    let mut j = at;
    while j < name.len() {
        if starts(&name[j], q) {
            return Some(j);
        }
        j += 1;
    }
    None
}

/// [`prefix_match`] over code points: each query token, in order, takes
/// the first name token after the last one taken that it begins.
pub fn prefixed(query: &[Vec<u32>], name: &[Vec<u32>]) -> Option<usize> {
    if !query_ok(query) {
        return None;
    }
    let mut at = 0;
    let mut k = 0;
    while k < query.len() {
        match next_from(name, &query[k], at) {
            None => return None,
            Some(j) => at = j + 1,
        }
        k += 1;
    }
    Some(name.len() - query.len())
}

/// Whether `find` shows a hit: its record is not already shown (by an
/// earlier tier, or earlier in this one), it passes the filter, and fewer
/// than `limit` rows are shown. Every tier's hits go through it in tier
/// order, so a record appears once, under the first tier that found it.
pub fn admit(shown: usize, limit: usize, seen: bool, passes: bool) -> bool {
    shown < limit && !seen && passes
}

/// Whether `find` has shown as many rows as it may: then [`admit`] takes
/// no further hit, so a later tier need not run; before, it takes any hit
/// not yet shown that passes the filter.
pub fn full(shown: usize, limit: usize) -> bool {
    shown >= limit
}

/// One hit, in tier order: the record it names (numbered by the caller,
/// equal numbers for the same record) and whether it passes the filter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hit {
    pub record: u32,
    pub passes: bool,
}

/// Whether `record` is among `records`.
pub fn among(records: &[u32], record: u32) -> bool {
    let mut i = 0;
    while i < records.len() {
        if records[i] == record {
            return true;
        }
        i += 1;
    }
    false
}

/// The rows `find` shows: the positions in `hits` (every tier's hits, the
/// tiers in their fixed order) that [`admit`] takes, walking them in
/// order. So a record is shown once, under the first tier that found it,
/// and at most `limit` rows. The rows under a smaller limit are the first
/// rows under a larger one, and the rows of the first tiers alone are the
/// first rows of all of them (`proofs/Writfold/Show.lean`).
pub fn show(hits: &[Hit], limit: usize) -> Vec<usize> {
    let mut shown: Vec<usize> = Vec::new();
    let mut records: Vec<u32> = Vec::new();
    let mut i = 0;
    while i < hits.len() {
        let hit = hits[i];
        if admit(shown.len(), limit, among(&records, hit.record), hit.passes) {
            shown.push(i);
            records.push(hit.record);
        }
        i += 1;
    }
    shown
}

/// Whether `find` stops after its `exact` tier: the phrase is a record's
/// own ID and exactly one record has it. The rows it then shows are the
/// first rows of the full answer ([`show`] over a prefix of the hits).
pub fn exact_stops(id_shaped: bool, exact_hits: usize) -> bool {
    id_shaped && exact_hits == 1
}

/// The order in which one tier's hits are offered to [`show`] under
/// `find --context`: in a name tier (`exact`, `normalized`, `prefix`), the
/// hits whose record is in the context's project first, each side in its
/// own order (a stable partition); in any other tier, unchanged. Always a
/// permutation of the tier's positions, so no hit is added or dropped and
/// a record still shows under the first tier that found it.
pub fn context_order(name_tier: bool, in_context: &[bool]) -> Vec<usize> {
    let mut order = Vec::new();
    // Outside a name tier every position is kept by the first pass.
    let all = !name_tier;
    let first = true;
    let mut i = 0;
    while i < in_context.len() {
        if all || in_context[i] == first {
            order.push(i);
        }
        i += 1;
    }
    if name_tier {
        let rest = false;
        let mut j = 0;
        while j < in_context.len() {
            if all || in_context[j] == rest {
                order.push(j);
            }
            j += 1;
        }
    }
    order
}

/// Whether a shown hit is strong enough to carry neighbour lines: it came
/// from the `exact` tier, or it is the only `normalized` hit.
pub fn strong(exact: bool, normalized: bool, normalized_hits: usize) -> bool {
    exact || (normalized && normalized_hits == 1)
}

/// How many of a record's `edges` are shown as neighbour lines, and how
/// many are left to a `+N more` line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Lines {
    pub shown: usize,
    pub more: usize,
}

/// The neighbour lines of a hit with `edges` edges: none unless it is
/// [`strong`]; else at most `k`, the rest counted. Lines, never rows: the
/// rows [`show`] gives do not depend on them.
pub fn neighbours(strong: bool, edges: usize, k: usize) -> Lines {
    if !strong {
        Lines { shown: 0, more: 0 }
    } else if edges <= k {
        Lines {
            shown: edges,
            more: 0,
        }
    } else {
        Lines {
            shown: k,
            more: edges - k,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Lines, context_order, neighbours, norm, prefix_match, strong, tokens};

    #[test]
    fn context_order_partitions_name_tiers_only() {
        let flags = [false, true, false, true];
        assert_eq!(context_order(true, &flags), [1, 3, 0, 2]);
        assert_eq!(context_order(false, &flags), [0, 1, 2, 3]);
        assert_eq!(context_order(true, &[false, false]), [0, 1]);
        assert!(context_order(true, &[]).is_empty());
    }

    #[test]
    fn neighbours_only_for_strong_hits() {
        assert!(strong(true, false, 0));
        assert!(strong(false, true, 1));
        assert!(!strong(false, true, 2));
        assert!(!strong(false, false, 1));
        assert_eq!(neighbours(false, 9, 5), Lines { shown: 0, more: 0 });
        assert_eq!(neighbours(true, 3, 5), Lines { shown: 3, more: 0 });
        assert_eq!(neighbours(true, 9, 5), Lines { shown: 5, more: 4 });
    }

    #[test]
    fn norm_folds_case_and_punctuation() {
        let table = [
            ("harbor api", "harbor-api"),
            ("harbor_api", "harbor-api"),
            ("HAPI", "hapi"),
            ("  Harbor -- API!  ", "harbor-api"),
            ("runbook:ops/restart-harbor", "runbook-ops-restart-harbor"),
            ("Staging sweep", "staging-sweep"),
            ("Ünïcode Ä", "ünïcode-ä"),
            ("", ""),
            ("--", ""),
        ];
        for (text, want) in table {
            assert_eq!(norm(text), want, "{text}");
        }
        assert_eq!(tokens("a-b-c"), ["a", "b", "c"]);
        assert!(tokens("").is_empty());
    }

    #[test]
    fn prefix_match_keeps_order_and_needs_enough_query() {
        let name = ["repo", "jmga", "web", "app"];
        let table: [(&[&str], &[&str], Option<usize>); 9] = [
            (&["jmga", "web"], &name, Some(2)),
            (&["quay", "work"], &["quay", "worker"], Some(0)),
            (&["work", "quay"], &["quay", "worker"], None),
            (&["quay"], &["quay", "worker"], Some(1)),
            (&["qua"], &["quay", "worker"], None),
            (&["re", "a"], &name, Some(2)),
            (&["web", "web"], &name, None),
            (&["x", "y"], &name, None),
            (&[], &name, None),
        ];
        for (query, name, want) in table {
            assert_eq!(prefix_match(query, name), want, "{query:?} {name:?}");
        }
    }
}
