//! `path A B [--rel R,…] [--direction in|out|both] [--depth N]` (#312): a
//! shortest path of authored links from A to B, as `hop` rows each citing
//! the link that made it. The search is the bounded breadth-first walk of
//! `impact`; a path is printed only after the proved
//! [`writfold_core::walk::chain`] accepts it against the edges the walk
//! read. "No path" is said only when the walk was complete within its
//! limits ([`writfold_core::walk::complete_within`]); otherwise the answer
//! is unknown. Tested IO: the search is property-tested, the checks proved.
use super::impact::{Direction, arcs, follow, restrict, start, tally, terminal, work};
use crate::emit::{Answer, Row, Walked};
use crate::error::Result;
use crate::index::query::Edge;
use crate::session::Session;
use std::collections::BTreeMap;
use writfold_core::walk::{Follow, Reached, chain, walk};

/// The path the walk found, as the nodes after `from`, from the walk's
/// first-reached edges; `None` when `to` was not reached.
fn found<'a>(
    reached: &'a [Reached<Edge>],
    (from, to): (&str, &str),
) -> Option<Vec<&'a Reached<Edge>>> {
    let by: BTreeMap<&str, &Reached<Edge>> = reached.iter().map(|r| (r.node.as_str(), r)).collect();
    let mut hops = Vec::new();
    let mut at = to;
    while at != from {
        let hop = *by.get(at)?;
        hops.push(hop);
        at = hop.from.as_str();
        if hops.len() > reached.len() {
            return None;
        }
    }
    hops.reverse();
    Some(hops)
}

/// Whether `chain` accepts `hops` against the edges the walk read.
fn checked(read: &[(String, String)], (from, to): (&str, &str), hops: &[&Reached<Edge>]) -> bool {
    let mut names: BTreeMap<&str, usize> = BTreeMap::new();
    for (a, b) in read {
        let next = names.len();
        names.entry(a.as_str()).or_insert(next);
        let next = names.len();
        names.entry(b.as_str()).or_insert(next);
    }
    let edges: Vec<(usize, usize)> = read
        .iter()
        .filter_map(|(a, b)| Some((*names.get(a.as_str())?, *names.get(b.as_str())?)))
        .collect();
    let path: Option<Vec<usize>> = hops
        .iter()
        .map(|h| names.get(h.node.as_str()).copied())
        .collect();
    let (Some(path), Some(a), Some(b)) = (path, names.get(from), names.get(to)) else {
        return hops.is_empty() && from == to;
    };
    chain(&edges, *a, &path, *b)
}

fn hop_row(reached: &Reached<Edge>) -> Row {
    let edge = &reached.edge;
    let mut flags = Vec::new();
    if edge.src != reached.from {
        flags.push("against".to_owned());
    }
    Row {
        kind: "hop",
        id: edge.src.clone(),
        text: format!("{} {}", edge.rel, edge.dst),
        path: Some(edge.path.clone()),
        line: Some(edge.line),
        flags,
        edge: Some(Walked {
            from: reached.from.clone(),
            rel: edge.rel.clone(),
            to: reached.node.clone(),
            origin: edge.origin.clone(),
            depth: reached.depth,
        }),
        ..Row::default()
    }
}

/// The rows, words and notes of the outcome: found, none or unknown.
fn verdict(
    answer: &mut Answer,
    hops: Option<Vec<&Reached<Edge>>>,
    result: &writfold_core::walk::Walk<Edge>,
    (a, b, direction, depth): (&str, &str, Direction, usize),
) {
    match hops {
        Some(hops) => {
            answer.rows = hops.iter().map(|h| hop_row(h)).collect();
            answer.counts.push(("hops", hops.len()));
            answer.words.push(("path", "found".into()));
            answer.notes.push(format!(
                "a shortest path of {} hop(s) from {a} to {b}",
                hops.len()
            ));
        }
        None if result.complete() => {
            answer.words.push(("path", "none".into()));
            answer.notes.push(format!(
                "no path from {a} to {b} within depth {depth}, direction {}",
                direction.name()
            ));
        }
        None => {
            answer.unknown = Some(if result.truncated {
                "work-limit"
            } else {
                "walk-incomplete"
            });
            answer.words.push(("path", "unknown".into()));
            answer.notes.push(format!(
                "no path was found from {a} to {b}, but the walk did not cover everything reachable (frontier or skipped links left, or the work limit hit): this is not a no"
            ));
        }
    }
}

/// The answer of `path`, with its verb name and frame arguments.
pub fn answer(
    session: &Session<'_>,
    (from, to): (&str, &str),
    rels: &[String],
    (direction, depth): (Direction, usize),
) -> Result<(Answer, &'static str, Vec<String>)> {
    let mut args = vec![
        from.to_owned(),
        to.to_owned(),
        format!("depth={depth}"),
        format!("direction={}", direction.name()),
    ];
    if !rels.is_empty() {
        args.push(format!("rel={}", rels.join(",")));
    }
    let (a, b) = match (start(session, from)?, start(session, to)?) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(answer), _) | (_, Err(answer)) => return Ok((answer, "path", args)),
    };
    let (mut failure, mut read) = (None, Vec::new());
    let limit = work();
    let result = walk(
        &a,
        (depth, limit),
        |node, room| {
            let (found, more) = arcs(session, node, direction, room).unwrap_or_else(|error| {
                failure.get_or_insert(error);
                (Vec::new(), true)
            });
            let found = restrict(found, rels);
            for arc in &found {
                if follow(&arc.edge, false) == Follow::Yes {
                    read.push((node.to_owned(), arc.other.clone()));
                }
            }
            (found, more)
        },
        |edge| follow(edge, false),
        terminal,
    );
    if let Some(error) = failure {
        return Err(error);
    }
    let mut answer = Answer::default();
    let hops = found(&result.reached, (&a, &b)).filter(|h| checked(&read, (&a, &b), h));
    let said = (a.as_str(), b.as_str(), direction, depth);
    verdict(&mut answer, hops, &result, said);
    tally(&mut answer, &result, 0);
    answer
        .notes
        .extend(super::impact::rel_notes(session, rels)?);
    Ok((answer, "path", args))
}

#[cfg(test)]
mod tests {
    use super::checked;
    use crate::index::query::Edge;
    use writfold_core::walk::Reached;

    fn hop(from: &str, node: &str) -> Reached<Edge> {
        let edge = Edge {
            src: from.into(),
            rel: "depends-on".into(),
            dst: node.into(),
            origin: "relationship".into(),
            status: "active".into(),
            path: String::new(),
            line: 1,
            cite: None,
        };
        Reached {
            node: node.into(),
            depth: 1,
            from: from.into(),
            edge,
        }
    }

    /// A path is printed only when `walk::chain` accepts it: a forged hop
    /// list that skips an edge the walk read is refused, so removing the
    /// `chain` call fails this test.
    #[test]
    fn a_hop_list_with_a_gap_is_refused() {
        let read = vec![
            ("a".to_owned(), "b".to_owned()),
            ("b".to_owned(), "c".to_owned()),
        ];
        let (ab, bc, ac) = (hop("a", "b"), hop("b", "c"), hop("a", "c"));
        assert!(checked(&read, ("a", "c"), &[&ab, &bc]));
        assert!(
            !checked(&read, ("a", "c"), &[&ac]),
            "a hop the walk never read passed"
        );
        assert!(
            !checked(&read, ("a", "c"), &[&ab]),
            "a path that stops short passed"
        );
    }
}
