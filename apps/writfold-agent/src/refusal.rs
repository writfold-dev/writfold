//! A refusal as the harness shows it (#483): what was refused, the rule
//! and its file, what is owed (Core's own sentence, which names all three)
//! and one `next:` line. The words are Core's; this module only picks the
//! next step and reads whether the refusal is a rule's own deny or
//! something owed, from Core's judged rows. Tested-only: no decision is
//! made here; `native::policy::escalate` decides what a repeat becomes.
use serde_json::Value;
use writfold_core::{guard::Decision, native::policy::Refusal};
use writfold_harness::site::{Origin, Parts, Ruling, Verdict};
use writfold_kb::guard::{site::Sited, stop::Stopped};

/// Whether the refusal is something owed or a rule's own deny. Owed: a
/// refusing rule whose requirement Core offers a way to meet or set aside
/// (`way_past`). A delivery denial, an undecided site and a requirement
/// with no way past (`never`) are absolute, so a repeat never reaches the
/// operator; when unsure, absolute.
pub fn kind(sited: &Sited) -> Refusal {
    if sited.delivery || !sited.causes.is_empty() {
        return Refusal::Rule;
    }
    let refusing: Vec<&Value> = sited
        .rules
        .iter()
        .filter(|row| row["effect"] != "pass")
        .collect();
    let owed = !refusing.is_empty()
        && refusing.iter().all(|row| {
            row["way_past"]
                .as_array()
                .is_some_and(|ways| !ways.is_empty())
        });
    if owed { Refusal::Owed } else { Refusal::Rule }
}

/// The ruling the harness is given: a question that stands in for a
/// refusal of something owed says so.
pub fn ruling(decided: Decision, shown: Decision) -> Ruling {
    match (decided, shown) {
        (Decision::Deny, Decision::Ask) => Ruling::Ask(Origin::Owed),
        _ => shown.into(),
    }
}

/// The refusal's parts, as fields of the refusing rules' judged rows: ids,
/// what they owe, their files. Nothing is read out of a sentence. `None`
/// when no rule refused (a delivery denial, an undecided site); a part the
/// rows do not state is `None` and the view prints Core's sentence for it.
/// `times` is how often this same call was refused, this one included.
pub fn parts(sited: &Sited, times: u32) -> Option<Box<Parts>> {
    let refusing: Vec<&Value> = (sited.rules.iter())
        .filter(|row| row["effect"] != "pass")
        .collect();
    if refusing.is_empty() {
        return None;
    }
    let joined = |items: Vec<&str>, by: &str| (!items.is_empty()).then(|| items.join(by));
    let ids = refusing
        .iter()
        .filter_map(|row| row["id"].as_str())
        .collect();
    let files = refusing
        .iter()
        .filter_map(|row| row["path"].as_str())
        .collect();
    let owes = (refusing.iter())
        .flat_map(|row| row["owes"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    Some(Box::new(Parts {
        rule: joined(ids, ", "),
        owes: joined(owes, "; "),
        file: joined(files, ", "),
        deny: kind(sited) == Refusal::Rule,
        times,
        carried: false,
        brought: Vec::new(),
    }))
}

/// A refused stop's parts, and what tells each of its rules' obligations
/// from another (#916).
pub fn stopped(rows: &[Stopped], cwd: &std::path::Path, verdict: &mut Verdict) {
    if rows.is_empty() {
        return;
    }
    let joined =
        |by: &str, part: fn(&Stopped) -> &str| rows.iter().map(part).collect::<Vec<_>>().join(by);
    let files: Vec<String> = (rows.iter())
        .map(|row| {
            let path = std::path::Path::new(&row.file);
            path.strip_prefix(cwd).unwrap_or(path).display().to_string()
        })
        .collect();
    verdict.parts = Some(Box::new(Parts {
        rule: Some(joined(", ", |row| &row.rule)),
        owes: Some(joined("; ", |row| &row.owes)),
        file: Some(files.join(", ")),
        deny: rows.iter().any(|row| row.never),
        times: 1,
        carried: false,
        brought: rows.iter().map(|row| row.brought.clone()).collect(),
    }));
}

/// A stop refusal's count as the harness bounds it: Core's `block N of M
/// this turn` is the hook's own count, which the harness does not keep;
/// the engine continues a turn at most `limit` times, then ends it with
/// this still owed (`stop_bounded`).
pub fn bounded(reason: &str, limit: u8) -> String {
    let Some(at) = reason.find("; block ") else {
        return reason.to_owned();
    };
    let Some(len) = reason[at..].find(" this turn") else {
        return reason.to_owned();
    };
    let end = at + len + " this turn".len();
    format!(
        "{}; the turn continues at most {limit} times, then ends with this owed{}",
        &reason[..at],
        &reason[end..]
    )
}

/// The one step that would meet what is owed: Core's own `next:` when it
/// wrote one, else the agent's way past the first refusing rule, else
/// what an undecided site or an absolute rule leaves.
pub fn next(sited: &Sited) -> String {
    if let Some(said) = sited.reasons.iter().find_map(|reason| said_next(reason)) {
        return said;
    }
    if let Some(way) = sited
        .rules
        .iter()
        .filter(|row| row["effect"] != "pass")
        .find_map(way_past)
    {
        return way;
    }
    if !sited.causes.is_empty() {
        return "writfold kb lint".to_owned();
    }
    let rule = sited
        .rules
        .iter()
        .find(|row| row["effect"] != "pass")
        .and_then(|row| row["id"].as_str())
        .unwrap_or("delivery");
    format!("none for an agent: rule {rule} denies this call; choose another call")
}

/// What a refusal says, in Core's words, one reason per line.
pub fn reason(sited: &Sited) -> String {
    enforced(&sited.reasons.join("\n"))
}

/// Core's words for a site it is only shown (a hook of another harness)
/// say "a guard, not enforcement". At a harness site the call cannot go
/// around it, so the harness says so instead.
pub fn enforced(reason: &str) -> String {
    reason
        .replace(
            "(a guard, not enforcement)",
            "(enforced at the harness site)",
        )
        .replace(
            "a guard, not enforcement; ",
            "enforced at the harness site; ",
        )
        .replace("a guard, not enforcement", "enforced at the harness site")
}

/// The text after Core's `next: `, up to the end of that clause.
pub fn said_next(reason: &str) -> Option<String> {
    let (_, rest) = reason.split_once("next: ")?;
    let end = [" (rule: ", "; "]
        .iter()
        .filter_map(|stop| rest.find(stop))
        .min()
        .unwrap_or(rest.len());
    let step = rest
        .get(..end)?
        .trim()
        .trim_start_matches("run ")
        .replace('`', "");
    (!step.is_empty()).then_some(step)
}

/// The agent's way to meet a rule's requirement, with the gate it owes
/// named when the requirement names one.
fn way_past(row: &Value) -> Option<String> {
    let way = row["way_past"]
        .as_array()?
        .iter()
        .find(|way| way["actor"] == "agent" && way["kind"] == "meet")?;
    let command = way["command"].as_str()?;
    let gate = row["owes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find_map(|owed| owed.split_once("gate ").map(|(_, rest)| rest))
        .and_then(|rest| rest.split_whitespace().next());
    Some(match gate {
        Some(id) => command.replace("<id>", id),
        None => command.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use writfold_core::guard::Decision;
    use writfold_core::site::{Basis, Posture};

    fn sited(reasons: &[&str], rows: Vec<Value>) -> Sited {
        let mut out = Sited::passed(Basis::Judged(Decision::Deny), Posture::Deny, String::new());
        out.decision = Decision::Deny;
        out.reasons = reasons.iter().map(|r| (*r).to_owned()).collect();
        out.rules = rows;
        out
    }

    #[test]
    fn a_stop_shows_the_harness_bound_not_the_hook_count() {
        let core = "writfold guard rule r (enforced at the harness site; block 1 of 2 this turn): ask first";
        assert_eq!(
            bounded(core, 2),
            "writfold guard rule r (enforced at the harness site; the turn continues at most 2 times, then ends with this owed): ask first"
        );
        assert_eq!(bounded("no count here", 2), "no count here");
    }

    #[test]
    fn core_s_own_next_step_is_taken_as_written() {
        let refused = sited(
            &[
                "writfold guard rule lookup (deny): owes: the harness has not reported a shell command `writfold kb find` since the last cut; next: run `writfold kb find` (rule: .writfold/guards/lookup.toml)",
            ],
            vec![json!({"id": "lookup", "effect": "deny", "owes": ["x"],
                "way_past": [{"actor": "agent", "kind": "record", "command": "writfold kb guard record"}]})],
        );
        assert_eq!(next(&refused), "writfold kb find");
        assert_eq!(kind(&refused), Refusal::Owed);
    }

    #[test]
    fn a_gate_owed_names_its_gate_in_the_way_past() {
        let row = json!({"id": "commit", "effect": "deny", "owes": ["gate unit [open]"],
            "way_past": [{"actor": "person", "kind": "waive", "command": "writfold kb gate waive <id>"},
                         {"actor": "agent", "kind": "meet", "command": "writfold kb gate run <id>"}]});
        assert_eq!(
            next(&sited(&["owes: gate unit [open]"], vec![row])),
            "writfold kb gate run unit"
        );
    }

    #[test]
    fn the_parts_are_the_judged_rows_fields_and_sit_inside_core_s_sentence() {
        let sentence = "writfold guard rule lookup (deny): owes: a read of docs; next: run `x` (rule: .writfold/guards/lookup.toml)";
        let row = json!({"id": "lookup", "path": ".writfold/guards/lookup.toml", "effect": "deny",
            "owes": ["a read of docs"],
            "way_past": [{"actor": "agent", "kind": "meet", "command": "x"}]});
        let refused = sited(&[sentence], vec![row]);
        let parts = parts(&refused, 2).unwrap_or_default();
        assert_eq!(parts.rule.as_deref(), Some("lookup"));
        assert_eq!(parts.owes.as_deref(), Some("a read of docs"));
        assert_eq!(parts.file.as_deref(), Some(".writfold/guards/lookup.toml"));
        assert!(!parts.deny);
        assert_eq!(parts.times, 2);
        for part in [&parts.rule, &parts.owes, &parts.file]
            .into_iter()
            .flatten()
        {
            assert!(sentence.contains(part.as_str()), "{part}");
        }
        assert!(super::parts(&sited(&["delivery"], vec![]), 1).is_none());
    }

    #[test]
    fn a_rule_that_owes_nothing_is_absolute() {
        let refused = sited(
            &["denied"],
            vec![json!({"id": "no-push", "effect": "deny",
            "owes": ["never"], "way_past": []})],
        );
        assert_eq!(kind(&refused), Refusal::Rule);
        assert!(next(&refused).contains("rule no-push denies this call"));
    }
}
