//! Run-record checks: gates of class `run-record`, judged over the run's
//! own records instead of code. What a run has written is read from two
//! places: its checkpoint entries (`checkpoint.md`) and the KB's files
//! outside `runs/` (from the index, as one digest), plus the pending
//! proposals that recorded it
//! ([`crate::proposal::for_run`]).
//!
//! A check looks at one window: from the event that began the current
//! plan step to now (the whole run when it has no plan). Its receipt binds
//! the window's run-record digest ([`digest`]), so it goes stale when the
//! run's records change, like a receipt whose scope moved. A done step's
//! window is closed by its `done-` record, so its receipts stay standing.
//!
//! These checks show that something was written, never that it is good:
//! pair one with an attested gate whose instructions say what a good
//! backfill or reflection covers.
use super::event::Baseline;
use crate::error::Result;
use crate::index::query::Rec;
use crate::session::Session;
use serde_json::json;
use sha2::{Digest, Sha256};

/// The built-in requirements a `require` list may name.
pub const REQUIREMENTS: [&str; 2] = ["research.backfilled", "run.reflected"];

/// Refuse an unknown or repeated requirement.
pub fn known(require: &[String]) -> std::result::Result<(), String> {
    for (n, name) in require.iter().enumerate() {
        if !REQUIREMENTS.contains(&name.as_str()) {
            return Err(format!(
                "require {name:?} is not a built-in requirement ({})",
                REQUIREMENTS.join(", ")
            ));
        }
        if require[..n].contains(name) {
            return Err(format!("require names {name} twice"));
        }
    }
    Ok(())
}

/// The run's records now.
#[derive(Clone, Debug, Default)]
pub struct Records {
    /// The text of each checkpoint entry, in file order.
    pub entries: Vec<String>,
    /// Run-relative key for each entry (`checkpoints/<name>.md` or `checkpoint.md#<n>`).
    pub entry_keys: Vec<String>,
    pub kb: String,
    pub proposals: u64,
}

/// A step's `saw`-based window (#1775): entry membership is decided by
/// [`writfold_core::reroute::window_member`] and KB change by
/// [`writfold_core::reroute::kb_changed_since`].
#[derive(Clone, Debug, Default)]
pub struct SawWindow {
    pub prev_saw: Vec<String>,
    pub step_saw: Vec<String>,
    pub closed: bool,
    pub prev_kb: Vec<String>,
}

impl Records {
    pub fn baseline(&self) -> Baseline {
        Baseline {
            entries: u64::try_from(self.entries.len()).unwrap_or(u64::MAX),
            kb: self.kb.clone(),
            proposals: self.proposals,
        }
    }
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::hex::hex(&Sha256::digest(bytes)))
}

/// Read the run's records: its checkpoint entries, the KB digest (files outside `runs/`, from the index) and proposals.
pub fn observe(session: &Session<'_>, rec: &Rec) -> Result<Records> {
    let run_dir = crate::runs::dir(rec);
    let prefix = format!("{run_dir}/");
    let mut legacy_idx: usize = 0;
    let mut entries = Vec::new();
    let mut entry_keys = Vec::new();
    for entry in crate::runs::entries(session, rec) {
        // Trimmed: appending an entry moves the blank line that ends the
        // one before it, which must not change that entry.
        let text = session
            .lines(&entry.path, entry.section.first + 1, entry.section.last)
            .join("\n")
            .trim()
            .to_owned();
        let rel = entry
            .path
            .strip_prefix(&prefix)
            .unwrap_or(&entry.path)
            .to_owned();
        let key = if rel == "checkpoint.md" {
            legacy_idx += 1;
            format!("checkpoint.md#{legacy_idx}")
        } else {
            rel
        };
        entries.push(text);
        entry_keys.push(key);
    }
    let mut statement = session.conn.prepare(
        "SELECT path, hex(sha256) FROM files WHERE path NOT LIKE 'runs/%' ORDER BY path",
    )?;
    let mut hash = Sha256::new();
    let rows = statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (path, digest) = row?;
        hash.update(format!("{path}\0{digest}\n").as_bytes());
    }
    // Pending proposals in the local queue that recorded this run. An
    // accepted one is a KB record by then, which `run.reflected` counts as
    // a change of the KB digest within the window.
    let proposals = crate::proposal::for_run(session.ws, &rec.id);
    Ok(Records {
        entries,
        entry_keys,
        kb: format!("sha256:{}", crate::hex::hex(&hash.finalize())),
        proposals: u64::try_from(proposals).unwrap_or(u64::MAX),
    })
}

fn upto(n: u64) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// The run-record digest of a window: where it began (`None`: the start
/// of the run), where it ends, and every checkpoint entry up to its end.
/// Any change to those records changes it; nothing after the end does.
pub fn digest(begin: Option<&Baseline>, end: &Baseline, records: &Records) -> String {
    let edge = |b: &Baseline| json!({"entries": b.entries, "kb": b.kb, "proposals": b.proposals});
    let shown: Vec<String> = records
        .entries
        .iter()
        .take(upto(end.entries))
        .map(|e| sha(e.as_bytes()))
        .collect();
    let value = json!({"begin": begin.map(edge), "end": edge(end), "entries": shown});
    sha(crate::gate::receipt::canonical(&value).as_bytes())
}

/// What a run-record check found.
#[derive(Clone, Debug, Default)]
pub struct Verdict {
    pub pass: bool,
    /// Records that count as evidence.
    pub evidence: usize,
    /// One line per unmet requirement.
    pub findings: Vec<String>,
}

fn starts(line: &str, word: &str) -> bool {
    line.trim_start()
        .get(..word.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(word))
}

/// The run-record digest of a window: `saw`-based when `saw` is present
/// (#1775), else legacy [`digest`].
pub fn digest_for(
    begin: Option<&Baseline>,
    end: &Baseline,
    saw: Option<&SawWindow>,
    records: &Records,
) -> String {
    let Some(sw) = saw else {
        return digest(begin, end, records);
    };
    let (prior, in_window, kb_changed) = select_saw(sw, &end.kb, records);
    let prior_hashes: Vec<String> = prior.iter().map(|e| sha(e.as_bytes())).collect();
    let window_hashes: Vec<String> = in_window.iter().map(|e| sha(e.as_bytes())).collect();
    let value = json!({
        "mode": "saw",
        "kb_changed": kb_changed,
        "kb": end.kb,
        "proposals": end.proposals,
        "prior": prior_hashes,
        "window": window_hashes,
    });
    sha(crate::gate::receipt::canonical(&value).as_bytes())
}

/// Partition `records.entries` into prior-seen entries and this step's window
/// entries using [`writfold_core::reroute::window_member`], and check KB
/// change using [`writfold_core::reroute::kb_changed_since`].
fn select_saw<'a>(
    sw: &SawWindow,
    present_kb: &str,
    records: &'a Records,
) -> (Vec<&'a str>, Vec<&'a str>, bool) {
    use std::collections::BTreeMap;
    let mut ids: BTreeMap<String, u32> = BTreeMap::new();
    let mut intern = |s: &str| -> u32 {
        if let Some(&id) = ids.get(s) {
            return id;
        }
        let next = u32::try_from(ids.len() + 1).unwrap_or(u32::MAX);
        ids.insert(s.to_owned(), next);
        next
    };
    let prev_ids: Vec<u32> = sw.prev_saw.iter().map(|s| intern(s)).collect();
    let step_ids: Vec<u32> = sw.step_saw.iter().map(|s| intern(s)).collect();
    let mut prior = Vec::new();
    let mut in_window = Vec::new();
    for (idx, text) in records.entries.iter().enumerate() {
        let key = records
            .entry_keys
            .get(idx)
            .map(String::as_str)
            .unwrap_or("");
        let rid = intern(key);
        if writfold_core::reroute::window_member(rid, &prev_ids, &step_ids, sw.closed) {
            in_window.push(text.as_str());
        } else if prev_ids.contains(&rid) {
            prior.push(text.as_str());
        }
    }
    let mut kb_ids: BTreeMap<String, u32> = BTreeMap::new();
    let mut intern_kb = |s: &str| -> u32 {
        if let Some(&id) = kb_ids.get(s) {
            return id;
        }
        let next = u32::try_from(kb_ids.len() + 1).unwrap_or(u32::MAX);
        kb_ids.insert(s.to_owned(), next);
        next
    };
    let prev_kb_ids: Vec<u32> = sw.prev_kb.iter().map(|k| intern_kb(k)).collect();
    let present_kb_id = intern_kb(present_kb);
    let kb_changed = writfold_core::reroute::kb_changed_since(present_kb_id, &prev_kb_ids);
    (prior, in_window, kb_changed)
}

/// Evaluate `require` over a step window: `saw`-based when `saw` is present
/// (#1775), else legacy [`evaluate`].
pub fn evaluate_for(
    require: &[String],
    begin: Option<&Baseline>,
    end: &Baseline,
    saw: Option<&SawWindow>,
    records: &Records,
) -> Verdict {
    let Some(sw) = saw else {
        return evaluate(require, begin, end, records);
    };
    let (prior, in_window, kb_changed) = select_saw(sw, &end.kb, records);
    let mut all_upto: Vec<&str> = prior;
    all_upto.extend(in_window.iter().copied());
    evaluate_entries(require, &in_window, &all_upto, kb_changed, end.proposals)
}

fn evaluate_entries(
    require: &[String],
    in_window: &[&str],
    all_upto: &[&str],
    kb_changed: bool,
    proposals: u64,
) -> Verdict {
    let mut verdict = Verdict {
        pass: true,
        ..Verdict::default()
    };
    for name in require {
        let (met, evidence, missing) = match name.as_str() {
            "research.backfilled" => {
                let cited = in_window
                    .iter()
                    .filter(|e| {
                        crate::parse::cite::tokens(e)
                            .iter()
                            .any(|c| !c.illustrative)
                    })
                    .count();
                let n = cited + usize::from(kb_changed);
                (
                    n > 0,
                    n,
                    "research.backfilled: since the step began, no KB record changed and no checkpoint holds a citation".to_owned(),
                )
            }
            _ => {
                let reflected = all_upto.iter().filter(|e| starts(e, "reflection:")).count();
                let answered = proposals > 0
                    || kb_changed
                    || all_upto
                        .iter()
                        .any(|e| e.lines().any(|l| starts(l, "no proposal")));
                let missing = match (reflected > 0, answered) {
                    (false, _) => "run.reflected: no checkpoint entry starts with \"reflection:\"",
                    (true, _) => {
                        "run.reflected: no proposal (pending, or accepted as a KB record in this step), and no line saying \"no proposal\""
                    }
                };
                (reflected > 0 && answered, reflected, missing.to_owned())
            }
        };
        verdict.evidence += evidence;
        if !met {
            verdict.pass = false;
            verdict.findings.push(missing);
        }
    }
    verdict
}

/// Evaluate `require` over a window.
pub fn evaluate(
    require: &[String],
    begin: Option<&Baseline>,
    end: &Baseline,
    records: &Records,
) -> Verdict {
    let upto_end = &records.entries[..upto(end.entries).min(records.entries.len())];
    let from = begin.map_or(0, |b| upto(b.entries)).min(upto_end.len());
    let mut verdict = Verdict {
        pass: true,
        ..Verdict::default()
    };
    for name in require {
        let (met, evidence, missing) = match name.as_str() {
            "research.backfilled" => {
                let cited = upto_end[from..]
                    .iter()
                    .filter(|e| {
                        crate::parse::cite::tokens(e)
                            .iter()
                            .any(|c| !c.illustrative)
                    })
                    .count();
                let kb = usize::from(begin.is_some_and(|b| b.kb != end.kb));
                let n = cited + kb;
                (n > 0, n, "research.backfilled: since the step began, no KB record changed and no checkpoint holds a citation".to_owned())
            }
            _ => {
                let reflected = upto_end.iter().filter(|e| starts(e, "reflection:")).count();
                let answered = end.proposals > 0
                    || begin.is_some_and(|b| b.kb != end.kb)
                    || upto_end
                        .iter()
                        .any(|e| e.lines().any(|l| starts(l, "no proposal")));
                let missing = match (reflected > 0, answered) {
                    (false, _) => "run.reflected: no checkpoint entry starts with \"reflection:\"",
                    (true, _) => {
                        "run.reflected: no proposal (pending, or accepted as a KB record in this step), and no line saying \"no proposal\""
                    }
                };
                (reflected > 0 && answered, reflected, missing.to_owned())
            }
        };
        verdict.evidence += evidence;
        if !met {
            verdict.pass = false;
            verdict.findings.push(missing);
        }
    }
    verdict
}

#[cfg(test)]
mod tests {
    use super::{Records, digest, evaluate, known};

    fn records(entries: &[&str]) -> Records {
        Records {
            entries: entries.iter().map(|e| (*e).to_owned()).collect(),
            entry_keys: (1..=entries.len())
                .map(|i| format!("checkpoints/e{i}.md"))
                .collect(),
            kb: "sha256:00".into(),
            proposals: 0,
        }
    }

    #[test]
    fn requirements_pass_and_fail() {
        let need = |n: &str| vec![n.to_owned()];
        assert!(known(&need("research.backfilled")).is_ok());
        assert!(known(&need("vibes")).is_err());
        assert!(known(&[need("run.reflected"), need("run.reflected")].concat()).is_err());
        let mut r = records(&["started"]);
        let begin = r.baseline();
        r.entries.push("looked around".into());
        let end = r.baseline();
        assert!(!evaluate(&need("research.backfilled"), Some(&begin), &end, &r).pass);
        r.entries.push("read ⟦cite kind=src path=a.c⟧".into());
        assert!(
            evaluate(
                &need("research.backfilled"),
                Some(&begin),
                &r.baseline(),
                &r
            )
            .pass
        );
        let mut kb = end.clone();
        kb.kb = "sha256:11".into();
        assert!(evaluate(&need("research.backfilled"), Some(&begin), &kb, &r).pass);
        // A citation from before the step does not count for it.
        let before = r.baseline();
        assert!(!evaluate(&need("research.backfilled"), Some(&before), &before, &r).pass);
        let reflect = need("run.reflected");
        assert!(!evaluate(&reflect, None, &r.baseline(), &r).pass);
        r.entries.push("Reflection: the plan was too coarse".into());
        let half = evaluate(&reflect, None, &r.baseline(), &r);
        assert!(!half.pass && half.findings[0].contains("no proposal"));
        // A pending proposal of the run answers it; so does a KB record
        // written in the step (an accepted proposal).
        let mut proposed = r.clone();
        proposed.proposals = 1;
        assert!(evaluate(&reflect, None, &proposed.baseline(), &proposed).pass);
        let mut accepted = r.baseline();
        accepted.kb = "sha256:22".into();
        assert!(evaluate(&reflect, Some(&r.baseline()), &accepted, &r).pass);
        r.entries
            .push("reflection: fine\nNo proposal: nothing to change".into());
        assert!(evaluate(&reflect, None, &r.baseline(), &r).pass);
    }

    #[test]
    fn the_digest_moves_with_the_records_and_not_after_the_window() {
        let mut r = records(&["a"]);
        let end = r.baseline();
        let before = digest(None, &end, &r);
        r.entries.push("b".into());
        assert_eq!(digest(None, &end, &r), before, "an entry after the end");
        r.entries[0] = "a, edited".into();
        assert_ne!(digest(None, &end, &r), before);
        assert_ne!(digest(Some(&end), &end, &records(&["a"])), before);
    }
}
