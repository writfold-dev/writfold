//! What one prompt's reads bring (#1048).
use super::*;
use writfold_harness::event::{PROMPT_BYTES, within};
use writfold_harness::tool::Allowed;

/// The harness's reads for one prompt, over generated files and orders: the
/// lines sent, with their numbers, stay within the total, no line is cut, and every
/// receipt is what `cover` gives for the bytes returned (#1048).
#[test]
fn the_files_of_a_prompt_stay_within_its_total() -> Result<(), String> {
    let (_guard, tree) = dir("total")?;
    let read = Read {
        work: Default::default(),
        trees: Default::default(),
        tree: tree.clone(),
        seen: crate::seen::Seen::default(),
        retained: Retained::default(),
        pins: Pins::default(),
    };
    let mut seed = 5_u64;
    let mut next = |upto: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % upto
    };
    for round in 0..40 {
        let mut left = PROMPT_BYTES;
        let mut sent = 0;
        for at in 0..8 {
            let line = "x".repeat(usize::try_from(next(400)).unwrap_or(0)) + "\n";
            let file = line.repeat(usize::try_from(next(2500)).unwrap_or(0));
            let name = format!("f{round}-{at}");
            std::fs::write(tree.join(&name), &file).map_err(|e| e.to_string())?;
            if left == 0 {
                break;
            }
            let out = read.run(&call(&name, &within(left)), &Allowed::none(), &mut |_| {});
            if out.status != Status::Ok {
                assert!(out.text.contains("this prompt are used"), "{}", out.text);
                continue;
            }
            let lines = out.receipt.lines.ok_or("no lines")?;
            let bytes = line
                .len()
                .saturating_mul(usize::try_from(lines.returned).unwrap_or(0));
            let numbered = bound::gutter(file.get(..bytes).ok_or("cut")?, 1);
            sent += numbered.len();
            assert!(numbered.len() <= left, "{} of {left}", numbered.len());
            assert!(out.text.starts_with(&numbered), "whole lines");
            let whole = lines.returned == lines.total;
            assert_eq!(out.receipt.coverage == Coverage::Whole, whole);
            assert_eq!(out.text.contains("next: read"), !whole, "{name}");
            left = left.saturating_sub(out.text.len());
        }
        assert!(sent <= PROMPT_BYTES, "{sent}");
    }
    Ok(())
}

#[test]
fn a_prompts_read_sends_no_byte_of_a_file_that_is_not_text() -> Result<(), String> {
    let (_guard, tree) = dir("untext")?;
    let read = Read {
        work: Default::default(),
        trees: Default::default(),
        tree: tree.clone(),
        seen: crate::seen::Seen::default(),
        retained: Retained::default(),
        pins: Pins::default(),
    };
    let files: [(&str, &[u8], &str); 3] = [
        (
            "a.png",
            b"\x89PNG\r\n\x1a\nSENTINEL",
            "path only: an image, 16 bytes: pictures are not sent to the model yet\n",
        ),
        ("a.bin", b"SENTINEL\xff", "path only: not text, 9 bytes\n"),
        ("nul", b"SENTINEL\0", "path only: not text, 9 bytes\n"),
    ];
    for (name, bytes, said) in files {
        std::fs::write(tree.join(name), bytes).map_err(|e| e.to_string())?;
        let out = read.run(
            &call(name, &within(PROMPT_BYTES)),
            &Allowed::none(),
            &mut |_| {},
        );
        assert_eq!((out.text.as_str(), out.status), (said, Status::Ok));
        assert_eq!(out.receipt.coverage, Coverage::Unknown);
        // A model's own read is as it was.
        let own = read.run(&call(name, ""), &Allowed::none(), &mut |_| {});
        assert!(own.text.contains("SENTINEL"), "{}", own.text);
    }
    Ok(())
}
