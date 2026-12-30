//! `writfold kb vocab check`: every asset and relationship judged against
//! the vocabulary, each that is not `fits` or `free` listed as a row, and
//! the word `vocabulary=conforms|misfit|unknown` that
//! [`writfold_core::vocab::conforms`] gives from the counts. Exit 0 when
//! it conforms, 2 when it does not or cannot be told, 3 when a definition
//! does not read. Without a vocabulary the answer is unknown
//! (`no-vocabulary`): nothing was judged, so nothing conforms. Tested IO.
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::query;
use crate::session::Session;
use serde_json::json;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Fit, conforms};

/// What no vocabulary answers, for `kb vocab` and `kb vocab check`.
pub fn none() -> Answer {
    Answer {
        unknown: Some("no-vocabulary"),
        notes: vec![
            "no vocabulary is declared: add `.writfold/vocabulary/<name>.vocab` (or run `writfold kb vocab fmt` to convert legacy TOML)".into(),
        ],
        ..Answer::default()
    }
}

/// How many records of each fit.
#[derive(Default)]
pub(crate) struct Counts {
    pub fits: usize,
    pub misfit: usize,
    pub untyped: usize,
    pub free: usize,
    pub rules_total: usize,
    pub rules_held: usize,
    pub rules_violated: usize,
    pub rules_undecided: usize,
}

/// The `kb vocab check` answer (optionally filtered to one rule by `--rule NAME`).
pub fn answer(session: &Session<'_>) -> Result<Answer> {
    answer_rule(session, None)
}

/// The `kb vocab check [--rule NAME]` answer (#1759).
pub fn answer_rule(session: &Session<'_>, rule_filter: Option<&str>) -> Result<Answer> {
    let Some(vocabulary) = session.vocabulary() else {
        return Ok(none());
    };
    let (mut answer, mut counts) = if rule_filter.is_some() {
        (Answer::default(), Counts::default())
    } else {
        judged(session, vocabulary)?
    };
    judge_rules(session, vocabulary, rule_filter, &mut answer, &mut counts)?;
    summarise(&mut answer, &counts, Since::default(), vocabulary);
    Ok(answer)
}

fn judge_rules(
    session: &Session<'_>,
    vocabulary: &super::Vocabulary,
    rule_filter: Option<&str>,
    answer: &mut Answer,
    counts: &mut Counts,
) -> Result<()> {
    let verdicts = super::rule_eval::check_all(session, vocabulary)?;
    for rv in verdicts {
        if let Some(want) = rule_filter
            && rv.name != want
        {
            continue;
        }
        counts.rules_total += 1;
        match rv.fact {
            Fact::Met => counts.rules_held += 1,
            Fact::Unmet => {
                counts.rules_violated += 1;
                let mut more = Vec::new();
                for binding in &rv.bindings {
                    let parts: Vec<String> =
                        binding.iter().map(|(k, v)| format!("{k}={v}")).collect();
                    more.push(More {
                        label: "breaks",
                        text: parts.join(" "),
                        ..More::default()
                    });
                }
                answer.rows.push(Row {
                    kind: "rule",
                    id: rv.name.clone(),
                    status: Some("violated".into()),
                    text: rv.description.clone(),
                    path: Some(rv.path.clone()),
                    line: Some(rv.line),
                    more,
                    flags: vec!["vocab=misfit".into()],
                    ..Row::default()
                });
            }
            Fact::Unknown => {
                counts.rules_undecided += 1;
                let mut more = Vec::new();
                if let Some(why) = rv.reason {
                    more.push(More {
                        label: "reason",
                        text: why.to_owned(),
                        ..More::default()
                    });
                }
                if !rv.unread.is_empty() {
                    more.push(More {
                        label: "not-read",
                        text: rv.unread.join(", "),
                        ..More::default()
                    });
                }
                answer.rows.push(Row {
                    kind: "rule",
                    id: rv.name.clone(),
                    status: Some("unknown".into()),
                    text: rv.description.clone(),
                    path: Some(rv.path.clone()),
                    line: Some(rv.line),
                    more,
                    flags: vec!["vocab=untyped".into()],
                    ..Row::default()
                });
            }
        }
    }
    Ok(())
}

/// Every asset and relationship judged: the rows that do not fit, and the
/// counts. The verdict is left to [`summarise`].
pub(crate) fn judged(
    session: &Session<'_>,
    vocabulary: &super::Vocabulary,
) -> Result<(Answer, Counts)> {
    let clause = "kind IN ('asset', 'relationship') ORDER BY kind, id";
    let mut counts = Counts::default();
    let mut answer = Answer::default();
    // One snapshot for every record (#357): the counts read the coverage
    // `find --where` reads, and a record file that did not read, or whose
    // ID an earlier file claims, is untyped (law U), never zero.
    let snap = session.snapshot();
    for rec in query::records(&session.conn, clause, &[])? {
        let judged = super::places::judge_with(vocabulary, &session.conn, &rec, Some(snap));
        match judged.fit {
            Fit::Free => counts.free += 1,
            Fit::Fits => counts.fits += 1,
            Fit::Misfit => counts.misfit += 1,
            Fit::Untyped => counts.untyped += 1,
        }
        if matches!(judged.fit, Fit::Misfit | Fit::Untyped) {
            answer
                .rows
                .push(super::row::record_row_with(session, &rec, Some(&judged)));
        }
    }
    for av in super::acyclic::check_all(vocabulary, snap) {
        match av.fit {
            Fit::Fits | Fit::Free => {}
            Fit::Misfit => {
                counts.misfit += 1;
                answer.rows.push(Row {
                    kind: "relation",
                    id: av.relation.clone(),
                    status: Some("misfit".into()),
                    text: av.why.clone(),
                    path: Some(av.at.path.clone()),
                    line: Some(av.at.line),
                    more: vec![More {
                        label: "vocab",
                        text: av.why.clone(),
                        ..More::default()
                    }],
                    flags: vec!["vocab=misfit".into()],
                    ..Row::default()
                });
            }
            Fit::Untyped => {
                counts.untyped += 1;
                answer.rows.push(Row {
                    kind: "relation",
                    id: av.relation.clone(),
                    status: Some("untyped".into()),
                    text: av.why.clone(),
                    path: Some(av.at.path.clone()),
                    line: Some(av.at.line),
                    more: vec![More {
                        label: "vocab",
                        text: av.why.clone(),
                        ..More::default()
                    }],
                    flags: vec!["vocab=untyped".into()],
                    ..Row::default()
                });
            }
        }
    }
    counts.untyped += snap.unread();
    Ok((answer, counts))
}

/// What `vocab check --since` adds to the verdict (#288): each change that
/// left its table is a witness, as a misfit is; each change that could not
/// be judged, and history that is not local, is untyped. The numbers shown
/// stay those of the records.
#[derive(Default, Clone, Copy)]
pub(crate) struct Since {
    pub off: usize,
    pub unjudged: usize,
}

/// The verdict word from the counts ([`conforms`]), the numbers, and any
/// declaration that did not read.
pub(crate) fn summarise(answer: &mut Answer, c: &Counts, s: Since, v: &super::Vocabulary) {
    let mut verdict = conforms(
        c.fits + c.rules_held,
        c.misfit + s.off + c.rules_violated,
        c.untyped + s.unjudged + c.rules_undecided,
    );
    // A definition that did not read may refuse what nothing that did read
    // refuses (#1659): a misfit stays a witness, `conforms` is not said.
    let unread = v.unread_files(true, true, true);
    if !unread.is_empty() {
        answer.partial = true;
        answer.notes.push(format!(
            "{} did not read: what it declares cannot be told",
            unread.join(", ")
        ));
        if verdict == Fact::Met {
            verdict = Fact::Unknown;
        }
    }
    let said = match verdict {
        Fact::Met => "conforms",
        Fact::Unmet => "misfit",
        Fact::Unknown => "unknown",
    };
    let judged = c.fits + c.misfit + c.untyped;
    let numbers = [
        ("judged", judged),
        ("fits", c.fits),
        ("misfit", c.misfit),
        ("untyped", c.untyped),
        ("free", c.free),
    ];
    answer.words.push(("vocabulary", said.to_owned()));
    for (name, n) in numbers {
        answer.words.push((name, n.to_string()));
        answer.trailer_json.push((name, json!(n)));
    }
    if c.rules_total > 0 {
        for (name, n) in [
            ("rules", c.rules_total),
            ("held", c.rules_held),
            ("violated", c.rules_violated),
            ("undecided", c.rules_undecided),
        ] {
            answer.words.push((name, n.to_string()));
            answer.trailer_json.push((name, json!(n)));
        }
    }
    answer.words.push(("identity", short(&v.identity())));
    let well = match super::sema::well_formed(v) {
        Fact::Met => "yes",
        Fact::Unmet => "no",
        Fact::Unknown => "unknown",
    };
    answer.trailer_json.push(("well_formed", json!(well)));
    answer.flagged = verdict != Fact::Met;
    let mut report = v.report();
    report.extend(super::sema::of_vocabulary(v));
    report.sort();
    if !v.problems().is_empty() {
        answer.refused = true;
        answer.rows.extend(super::listing::invalid_rows(v));
    }
    // The faults between files are shown, and decide nothing (#291).
    answer.report = Some(report).filter(|r| !r.diagnostics.is_empty());
}

/// The first twelve hex digits, as the trailer shows an identity.
pub fn short(identity: &str) -> String {
    identity.chars().take(12).collect()
}
