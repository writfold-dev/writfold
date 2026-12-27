//! A journal written by hand, for what a scripted run cannot make: a line
//! that nothing accounts for, what a mode held unasked (#1297), and the
//! tables at two widths.
use super::{rows, tally::Tally};
use crate::journal;
use serde_json::json;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn counted(lines: &[serde_json::Value]) -> Result<Tally, Box<dyn std::error::Error>> {
    let dir = Dir::new("count-hand")?;
    let at = dir.join("session-x.jsonl");
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(&at, text)?;
    let mut tally = Tally::default();
    tally.add(
        &journal::view(&at)
            .map_err(|why| why.to_string())?
            .ok_or("no journal")?,
    );
    Ok(tally)
}

fn lines() -> Vec<serde_json::Value> {
    let call = |subject: &str| {
        json!({"applied": {"call": {"agent": 0, "tool": "read", "kind": "read",
               "subject": subject, "args": subject}}})
    };
    vec![
        json!({"applied": {"prompt": {"agent": 0, "text": "go"}}}),
        call("one"),
        call("two"),
        json!({"intent": {"call": 1, "agent": 0, "tool": "read", "kind": "read",
               "subject": "one", "args": "one", "held_by": "auto",
               "held": ["change", "network"]}}),
        json!({"released": {"agent": 0, "call": 1, "kind": "read", "how": "ok"}}),
        json!({"released": {"agent": 3, "call": 9, "kind": "shell", "how": "ok"}}),
    ]
}

#[test]
fn a_line_nothing_accounts_for_is_counted_and_a_held_right_stands_by_the_asked() -> TestResult {
    let tally = counted(&lines())?;
    let read = tally.tools.get("read").ok_or("no read")?;
    assert_eq!((read.calls, read.open), (2, 1));
    assert_eq!((tally.unmatched_calls, tally.strays), (1, 1));
    let said = rows::of(&tally, 80, |_| 1).join("\n");
    assert!(
        said.contains("calls that no line says the end of: 1"),
        "{said}"
    );
    assert!(
        said.contains("released lines with no call line: 1"),
        "{said}"
    );
    let network = said
        .lines()
        .find(|line| line.starts_with("network"))
        .ok_or("no row")?;
    let cells: Vec<&str> = network.split('│').map(str::trim).collect();
    assert_eq!(cells, ["network", "0", "0", "0", "0", "0", "1"], "{said}");
    // No request has counts: nothing is said as a zero.
    assert!(
        said.contains("not recorded tokens in, not recorded cached"),
        "{said}"
    );
    Ok(())
}

#[test]
fn every_table_is_aligned_and_within_the_width_at_80_and_at_120() -> TestResult {
    let tally = counted(&lines())?;
    for width in [80, 120] {
        let said = rows::of(&tally, width, |_| 1);
        assert!(
            said.iter().all(|line| line.chars().count() <= width),
            "{said:#?}"
        );
        let bars = |line: &str| -> Vec<usize> {
            let marks = line
                .chars()
                .enumerate()
                .filter(|(_, c)| matches!(c, '│' | '┼'));
            marks.map(|(at, _)| at).collect()
        };
        let mut tables = 0;
        for pair in said.windows(2) {
            let [above, below] = pair else { continue };
            if !bars(above).is_empty() && !bars(below).is_empty() {
                assert_eq!(bars(above), bars(below), "{said:#?}");
                tables += 1;
            }
        }
        assert!(tables >= 3, "{said:#?}");
    }
    Ok(())
}

#[test]
fn a_command_that_printed_and_then_exited_1_ended_non_zero() -> TestResult {
    let run = |call: u64, did: &str| {
        let outcome = json!({"status": "ok", "text": format!("out\n{did}"), "record": null,
               "source": null, "coverage": "whole", "lines": null, "did": [did]});
        [
            json!({"applied": {"call": {"agent": 0, "tool": "run", "kind": "shell",
                   "subject": "x", "args": call.to_string()}}}),
            json!({"intent": {"call": call, "agent": 0, "tool": "run", "kind": "shell",
                   "subject": "x", "args": call.to_string(), "held": []}}),
            json!({"applied": {"returned": {"call": call, "outcome": outcome}}}),
            json!({"released": {"agent": 0, "call": call, "kind": "shell", "how": "ok"}}),
        ]
    };
    let lines = [run(1, "exit 1"), run(2, "exit 0")].concat();
    let tally = counted(&lines)?;
    let tool = tally.tools.get("run").ok_or("no run")?;
    assert_eq!((tool.calls, tool.non_zero, tool.failures()), (2, 1, 0));
    Ok(())
}

/// A journal of a build from before #1693 already holds the summary's counts,
/// on its `digested` line: nothing has to be recorded again.
#[test]
fn a_summary_recorded_by_an_older_build_is_counted() -> TestResult {
    let counts = json!({"agent": 0, "input": 120, "output": 30, "tokens": 150,
                        "after": null, "cached": null, "written": null});
    let asked = json!({"applied": {"usage": counts}});
    let mut older = vec![asked.clone(); 4];
    older.push(
        json!({"applied": {"digested": {"agent": 0, "text": "THE SUMMARY",
                                               "none": null, "used": counts}}}),
    );
    // One that failed: it was sent, and no counts came.
    let none = json!({"agent": 0, "input": null, "output": null, "tokens": null,
                      "after": null, "cached": null, "written": null});
    older.push(json!({"applied": {"digested": {"agent": 0, "text": null,
                                               "none": "refused", "used": none}}}));
    let tally = counted(&older)?;
    let total = super::json::of(&tally)["total"].clone();
    for (key, want) in [
        ("requests", 5),
        ("summaries", 1),
        ("tokens_in", 600),
        ("tokens_out", 150),
    ] {
        assert_eq!(total[key], want, "{key}: {total}");
    }
    let said = rows::of(&tally, 80, |_| 1).join("\n");
    assert!(said.contains("5 requests answered"), "{said}");
    assert!(said.contains("of them, 1 is a cut's summary"), "{said}");
    Ok(())
}
