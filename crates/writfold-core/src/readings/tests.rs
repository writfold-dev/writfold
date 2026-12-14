use super::{Binding, Evidence, Workflow, binding, evidence};
use crate::guard::Fact::{Met, Unknown, Unmet};
use crate::verdict::Verdict::{self, *};

#[test]
fn binding_compares_only_nonempty_v3_revisions() {
    let revisions: [Option<&[u8]>; 6] = [
        None,
        Some(b""),
        Some(b"a"),
        Some(b"ab"),
        Some(b"ac"),
        Some(b"\0\xff"),
    ];
    for workflow in [Workflow::Earlier, Workflow::V3, Workflow::Other] {
        for recorded in revisions {
            for present in revisions {
                let matches = match (workflow, recorded, present) {
                    (Workflow::V3, Some([_, ..]), Some([_, ..])) => {
                        if recorded == present {
                            Met
                        } else {
                            Unmet
                        }
                    }
                    _ => Unknown,
                };
                let partial =
                    matches == Unknown && !(workflow == Workflow::Earlier && recorded.is_none());
                assert_eq!(
                    binding(workflow, recorded, present),
                    Binding { matches, partial },
                    "{workflow:?} {recorded:?} {present:?}"
                );
            }
        }
    }
}

#[cfg(test)]
fn check(seen: &[Option<Verdict>]) {
    let count = |choices: &[Verdict]| {
        seen.iter()
            .flatten()
            .filter(|v| choices.contains(v))
            .count()
    };
    let fresh = count(&[Fresh]);
    let stale = count(&[Changed, Gone, Moved, Renamed, Expired]);
    let unknown = count(&[Unverifiable, Marked, Due]);
    let unchecked = seen.iter().filter(|v| v.is_none()).count();
    assert_eq!(fresh + stale + unknown + unchecked, seen.len());
    for cut in [false, true] {
        for details in (0..=seen.len() + 1).chain([usize::MAX]) {
            let current = if !cut && !seen.is_empty() && fresh == seen.len() {
                Met
            } else if stale != 0 {
                Unmet
            } else {
                Unknown
            };
            let expected = Evidence {
                current,
                empty: !cut && seen.is_empty(),
                partial: cut || unknown + unchecked > 0,
                fresh,
                stale,
                unknown,
                unchecked,
                omitted: seen.iter().skip(details).count(),
            };
            assert_eq!(
                evidence(seen, cut, details),
                expected,
                "{seen:?} {cut} {details}"
            );
        }
    }
}

#[test]
fn evidence_counts_every_verdict_miss_cut_and_detail_limit() {
    let entries = [
        None,
        Some(Fresh),
        Some(Changed),
        Some(Gone),
        Some(Moved),
        Some(Renamed),
        Some(Expired),
        Some(Unverifiable),
        Some(Marked),
        Some(Due),
    ];
    check(&[]);
    for a in entries {
        check(&[a]);
        for b in entries {
            check(&[a, b]);
            for c in entries {
                check(&[a, b, c]);
            }
        }
        let mut six = [Some(Fresh); 6];
        six[5] = a;
        check(&six);
    }
    check(&entries);
}
