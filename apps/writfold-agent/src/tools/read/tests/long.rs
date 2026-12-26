//! A file longer than a read takes in (#1628).
use super::*;

#[test]
fn a_file_longer_than_a_read_takes_in_says_that_there_is_more() -> Result<(), String> {
    let (_guard, tree) = dir("long")?;
    // Lines of 100 bytes: the part taken in ends at line 167,772.
    let line = format!("{}\n", "x".repeat(99));
    let text = line.repeat(170_000);
    std::fs::write(tree.join("long.txt"), &text).map_err(|e| e.to_string())?;
    std::fs::write(tree.join("short.txt"), &line).map_err(|e| e.to_string())?;
    let read = Read {
        work: Default::default(),
        trees: Default::default(),
        tree: tree.clone(),
        seen: crate::seen::Seen::default(),
        retained: Retained::default(),
        pins: Pins::default(),
    };
    for args in ["", "L1-L3", "L167772-L167772"] {
        let out = crate::tools::done(&read, &call("long.txt", args));
        assert_eq!(out.status, Status::Ok, "{args}: {}", out.text);
        assert!(out.text.contains("there is more"), "{args}: {}", out.text);
        assert!(
            matches!(out.receipt.coverage, Coverage::Partial { .. }),
            "{args}"
        );
    }
    let out = crate::tools::done(&read, &call("long.txt", "L167773-L167774"));
    assert_eq!(out.status, Status::Error);
    assert!(out.text.contains("there is more"), "{}", out.text);
    let out = crate::tools::done(&read, &call("short.txt", ""));
    assert!(!out.text.contains("there is more"), "{}", out.text);
    assert_eq!(out.receipt.coverage, Coverage::Whole);
    Ok(())
}
