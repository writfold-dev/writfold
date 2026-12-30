//! Relation acyclicity kernel (`acyclic = true`, #1755).
//!
//! Built directly on the proved forward reachability kernel `rule::reach::reach`:
//! - `acyclic`: `Unmet` if any node reaches itself over certain edges (a witness),
//!   `Met` only when `whole` holds and no node can reach itself even through doubt,
//!   `Unknown` otherwise.
//! - `acyclic_write_admits`: refuses a new link `u -> v` iff `u == v` or `v`
//!   certainly reaches `u`; never refuses on a doubt (`Fact::Unknown`).

use super::reach::reach;
use super::sat_mul;
use crate::guard::Fact;
use alloc::vec::Vec;

/// Read matrix cell `(r, c)` in an `n × n` `Fact` adjacency matrix, defaulting to `Unknown`.
pub fn cell_fact(n: usize, between: &[Fact], r: usize, c: usize) -> Fact {
    let idx = sat_mul(r, n).saturating_add(c);
    if idx < between.len() {
        between[idx]
    } else {
        Fact::Unknown
    }
}

/// Extract row `src` (`between[src, 0..n]`).
pub fn row_facts(n: usize, between: &[Fact], src: usize) -> Vec<Fact> {
    let mut out = Vec::new();
    let mut j = 0;
    while j < n {
        out.push(cell_fact(n, between, src, j));
        j += 1;
    }
    out
}

/// Extract column `dst` (`between[0..n, dst]`).
pub fn col_facts(n: usize, between: &[Fact], dst: usize) -> Vec<Fact> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        out.push(cell_fact(n, between, i, dst));
        i += 1;
    }
    out
}

/// Whether node `x` reaches itself in one or more steps over `between`.
pub fn self_reach(whole: bool, n: usize, between: &[Fact], x: usize) -> Fact {
    let direct = cell_fact(n, between, x, x);
    let from_x = row_facts(n, between, x);
    let to_x = col_facts(n, between, x);
    reach(whole, n, direct, &from_x, &to_x, between)
}

/// Three-valued acyclicity over an `n × n` relation matrix (#1755):
/// - `Unmet` if any `x < n` certainly reaches itself (cycle witness).
/// - `Met` iff `whole` holds and every `x < n` certainly does not reach itself.
/// - `Unknown` otherwise.
pub fn acyclic(whole: bool, n: usize, between: &[Fact]) -> Fact {
    let mut all_unmet = true;
    let mut x = 0;
    while x < n {
        match self_reach(whole, n, between, x) {
            Fact::Met => return Fact::Unmet,
            Fact::Unknown => all_unmet = false,
            Fact::Unmet => {}
        }
        x += 1;
    }
    if whole && all_unmet {
        Fact::Met
    } else {
        Fact::Unknown
    }
}

/// Whether writing link `u -> v` on an acyclic relation is admitted (#1755):
/// refused iff `u == v` (`same_ends`) or `v` certainly reaches `u` (`Fact::Met`);
/// never refused on a doubt (`Fact::Unknown`).
pub fn acyclic_write_admits(same_ends: bool, target_reaches_source: Fact) -> bool {
    if same_ends {
        false
    } else {
        !matches!(target_reaches_source, Fact::Met)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_cycle_is_unmet_and_unread_withholds_met() {
        let m = Fact::Met;
        let u = Fact::Unmet;
        let q = Fact::Unknown;
        // 0 -> 1, 1 -> 0: cycle witness even when whole=false.
        let cyc = [u, m, m, u];
        assert_eq!(acyclic(false, 2, &cyc), Fact::Unmet);
        assert_eq!(acyclic(true, 2, &cyc), Fact::Unmet);
        // 0 -> 1 only: Met when whole=true, Unknown when whole=false.
        let dag = [u, m, u, u];
        assert_eq!(acyclic(true, 2, &dag), Fact::Met);
        assert_eq!(acyclic(false, 2, &dag), Fact::Unknown);
        // Unread edge 1 -> 0 turns DAG into Unknown, never Met.
        let doubt = [u, m, q, u];
        assert_eq!(acyclic(true, 2, &doubt), Fact::Unknown);
        // Write admission: refuses on Met or self-loop, never on Unknown.
        assert!(!acyclic_write_admits(true, Fact::Unmet));
        assert!(!acyclic_write_admits(false, Fact::Met));
        assert!(acyclic_write_admits(false, Fact::Unmet));
        assert!(acyclic_write_admits(false, Fact::Unknown));
    }
}
