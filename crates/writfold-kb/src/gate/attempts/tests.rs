use super::*;

fn line(v: serde_json::Value) -> String {
    format!("{v}\n")
}

#[test]
fn an_attempt_without_a_closing_is_open() {
    let text =
        line(serde_json::json!({"attempt":"a-1","gate":"unit","repo":"r","pid":1,"by":"s:3"}));
    let ledger = parse(&text);
    assert!(ledger.present);
    assert_eq!(ledger.open(), 1);
    assert_eq!(ledger.count(), 1);
    assert_eq!(ledger.rivals("unit", "other"), 1);
    assert_eq!(ledger.rivals("unit", "a-1"), 0);
}

#[test]
fn a_closing_claims_its_receipt_and_an_abandon_claims_none() {
    let mut text =
        line(serde_json::json!({"attempt":"a-1","gate":"unit","repo":"r","pid":1,"by":"s:3"}));
    text += &line(serde_json::json!({"attempt":"a-2","gate":"unit","repo":"r","pid":1}));
    text += &line(serde_json::json!({"closed":"a-1","receipt":"gates/unit-1.json"}));
    text += &line(serde_json::json!({"closed":"a-2","abandoned":true}));
    let ledger = parse(&text);
    assert_eq!(ledger.open(), 0);
    assert_eq!(ledger.claimed(), vec!["gates/unit-1.json"]);
    assert_eq!(ledger.attempts[1].state, State::Abandoned);
}

#[test]
fn a_torn_last_line_counts_as_open_never_as_clean() {
    let whole =
        line(serde_json::json!({"attempt":"a-1","gate":"unit","repo":"r","pid":1,"by":"s:3"}));
    let closed = line(serde_json::json!({"closed":"a-1","receipt":"x"}));
    // The closing was cut mid-line: the attempt is still open and the
    // fragment is counted too.
    let torn = format!("{whole}{}", &closed[..closed.len() - 3]);
    let ledger = parse(&torn);
    assert_eq!(ledger.open(), 2);
    // A complete-looking last line without its newline is torn as well.
    let bare = format!("{whole}{}", closed.trim_end());
    assert_eq!(parse(&bare).open(), 2);
}

#[test]
fn a_closing_of_an_unknown_attempt_is_not_clean() {
    let text = line(serde_json::json!({"closed":"ghost","receipt":"x"}));
    assert_eq!(parse(&text).open(), 1);
    assert_eq!(parse("not json\n").open(), 1);
}

#[test]
fn a_missing_ledger_is_not_present() {
    let ledger = Ledger::default();
    assert!(!ledger.present);
    assert_eq!(ledger.open(), 0);
    assert_eq!(ledger.count(), 0);
}

#[test]
fn concurrent_appenders_never_interleave_a_line() {
    let dir = std::env::temp_dir().join(format!("wf-attempts-{}", std::process::id()));
    let file = dir.join("run.jsonl");
    let workers: Vec<_> = (0..8)
        .map(|w| {
            let file = file.clone();
            std::thread::spawn(move || {
                for n in 0..40 {
                    let id = format!("a-{w}-{n}");
                    let v =
                        serde_json::json!({"attempt": id, "gate": "unit", "repo": "r", "pid": w});
                    append(&file, &v).unwrap_or_default();
                }
            })
        })
        .collect();
    for w in workers {
        w.join().unwrap_or_default();
    }
    let ledger = parse(&std::fs::read_to_string(&file).unwrap_or_default());
    assert_eq!(ledger.unreadable, 0);
    assert_eq!(ledger.attempts.len(), 320);
    std::fs::remove_dir_all(&dir).unwrap_or_default();
}

#[test]
fn a_line_over_4_kib_is_not_written() {
    let dir = std::env::temp_dir().join(format!("wf-attempts-big-{}", std::process::id()));
    let file = dir.join("run.jsonl");
    let big = serde_json::json!({"attempt": "x".repeat(5000)});
    assert!(append(&file, &big).is_err());
    assert!(!file.exists());
}

#[test]
fn a_fragment_a_killed_writer_left_never_glues_to_the_next_line() {
    let dir = std::env::temp_dir().join(format!("wf-attempts-glue-{}", std::process::id()));
    let file = dir.join("run.jsonl");
    std::fs::create_dir_all(&dir).unwrap_or_default();
    std::fs::write(&file, "{\"attempt\":\"a-1\",\"ga").unwrap_or_default();
    append(
        &file,
        &serde_json::json!({"attempt":"a-2","gate":"unit","repo":"r"}),
    )
    .unwrap_or_default();
    let ledger = parse(&std::fs::read_to_string(&file).unwrap_or_default());
    // The fragment is one unreadable line; the next attempt is whole.
    assert_eq!(ledger.attempts.len(), 1);
    assert_eq!(ledger.unreadable, 1);
    assert_eq!(ledger.open(), 2);
    std::fs::remove_dir_all(&dir).unwrap_or_default();
}

#[test]
fn only_the_operators_void_forgets_an_unreadable_line() {
    let text = "garbage\n{\"void\":1}\n";
    let ledger = parse(text);
    assert_eq!((ledger.unreadable, ledger.voided, ledger.open()), (1, 1, 0));
    let text = "garbage\nmore garbage\n{\"void\":1}\n";
    assert_eq!(parse(text).open(), 1);
}
