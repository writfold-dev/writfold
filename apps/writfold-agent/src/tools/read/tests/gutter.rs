//! The line numbers of a `read` (#968): the host's, put on after the kernel
//! has judged the bytes.
use super::*;

/// A tool over a tree holding `name` with `bytes`.
fn holding(name: &str, bytes: &[u8]) -> Result<(Dir, Read), String> {
    let (guard, tree) = dir(&format!("gutter-{name}"))?;
    std::fs::write(tree.join("f"), bytes).map_err(|e| e.to_string())?;
    let read = Read {
        pictures: Default::default(),
        work: Default::default(),
        trees: Default::default(),
        kb: tree.clone(),
        tree,
        seen: crate::seen::Seen::default(),
        retained: Retained::default(),
        pins: Pins::default(),
    };
    Ok((guard, read))
}

fn said(read: &Read, args: &str) -> Outcome {
    crate::tools::done(read, &call("f", args))
}

#[test]
fn each_line_stands_after_its_number_right_aligned_to_the_last() -> Result<(), String> {
    let (_guard, read) = holding("full", b"a\nb\r\n\nd")?;
    assert_eq!(said(&read, "").text, "1│a\n2│b\r\n3│\n4│d");
    assert_eq!(said(&read, "plain").text, "a\nb\r\n\nd");
    let (_guard, read) = holding("range", &numbered(100))?;
    let ranged = said(&read, "L40-L60").text;
    assert!(ranged.starts_with("40│40\n41│41\n"), "{ranged}");
    assert!(ranged.ends_with("\n60│60\n"), "{ranged}");
    assert!(
        said(&read, "L8-L10")
            .text
            .starts_with(" 8│8\n 9│9\n10│10\n")
    );
    assert_eq!(said(&read, "L2-L3 plain").text, "2\n3\n");
    Ok(())
}

#[test]
fn an_empty_file_has_no_gutter_and_a_long_line_has_one() -> Result<(), String> {
    let (_guard, read) = holding("empty", b"")?;
    assert_eq!(said(&read, "").text, "");
    let long = "x".repeat(10_000);
    let (_guard, read) = holding("long", long.as_bytes())?;
    assert_eq!(said(&read, "").text, format!("1│{long}"));
    Ok(())
}

#[test]
fn the_receipt_is_the_same_with_and_without_the_numbers() -> Result<(), String> {
    let (_guard, read) = holding("receipt", &numbered(3000))?;
    for range in ["", "L5-L9"] {
        let shown = said(&read, range);
        let plain = said(&read, format!("{range} plain").trim_start());
        assert_eq!(shown.receipt, plain.receipt, "{range:?}");
        assert_ne!(shown.text, plain.text);
    }
    // A file that is not text stays unknown: the numbers hide no gap.
    let (_guard, read) = holding("binary", b"a\n\xff\n")?;
    assert_eq!(said(&read, "").receipt.coverage, Coverage::Unknown);
    Ok(())
}

#[test]
fn only_lines_that_all_start_with_a_number_and_a_bar_look_numbered() {
    assert!(bound::guttered("1│a"));
    assert!(bound::guttered(" 9│a\n10│\n"));
    assert!(!bound::guttered(""));
    assert!(!bound::guttered("1│a\nb\n"));
    assert!(!bound::guttered("│a"));
    assert!(!bound::guttered("a│b"));
    assert!(!bound::guttered("1|a"));
}
