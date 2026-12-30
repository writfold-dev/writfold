//! What one prompt's reads bring (#1048).
use super::*;
use writfold_harness::event::{PROMPT_BYTES, within};

/// The harness's reads for one prompt, over generated files and orders: the
/// lines sent, with their numbers, stay within the total, no line is cut, and every
/// receipt is what `cover` gives for the bytes returned (#1048).
#[test]
fn the_files_of_a_prompt_stay_within_its_total() -> Result<(), String> {
    let (_guard, tree) = dir("total")?;
    let read = Read {
        pictures: Default::default(),
        work: Default::default(),
        trees: Default::default(),
        tree: tree.clone(),
        kb: tree.clone(),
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
            let out = crate::tools::done(&read, &call(&name, &within(left)));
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
fn a_prompts_and_models_read_send_no_byte_of_a_file_that_is_not_text() -> Result<(), String> {
    let (_guard, tree) = dir("untext")?;
    let seen = crate::seen::Seen::default();
    let read = Read {
        pictures: Default::default(),
        work: Default::default(),
        trees: Default::default(),
        tree: tree.clone(),
        kb: tree.clone(),
        seen: seen.clone(),
        retained: Retained::default(),
        pins: Pins::default(),
    };
    let png = b"\x89PNG\r\n\x1a\nSENTINEL".to_vec();
    let jpg = b"\xff\xd8\xff\xe0SENTINEL".to_vec();
    let gif = b"GIF89aSENTINEL\xff".to_vec();
    let mut kib_png = b"\x89PNG\r\n\x1a\n".to_vec();
    kib_png.resize(2048, b'X');
    let mut mib_bin = vec![0xff_u8; 1_258_291];
    mib_bin[0..8].copy_from_slice(b"SENTINEL");
    let files: [(&str, &[u8], &str); 7] = [
        (
            "a.png",
            &png,
            "path only: an image, 16 bytes: this model takes no pictures\n",
        ),
        (
            "b.jpg",
            &jpg,
            "path only: an image, 12 bytes: this model takes no pictures\n",
        ),
        (
            "c.gif",
            &gif,
            "path only: an image, 15 bytes: this model takes no pictures\n",
        ),
        (
            "big.png",
            &kib_png,
            "path only: an image, 2 KiB: this model takes no pictures\n",
        ),
        ("big.bin", &mib_bin, "path only: not text, 1.2 MiB\n"),
        ("a.bin", b"SENTINEL\xff", "path only: not text, 9 bytes\n"),
        ("nul", b"SENTINEL\0", "path only: not text, 9 bytes\n"),
    ];
    for (name, bytes, said) in files {
        std::fs::write(tree.join(name), bytes).map_err(|e| e.to_string())?;
        let prompt_out = crate::tools::done(&read, &call(name, &within(PROMPT_BYTES)));
        assert_eq!(
            (prompt_out.text.as_str(), prompt_out.status),
            (said, Status::Ok)
        );
        assert_eq!(prompt_out.receipt.coverage, Coverage::Unknown);
        // #1591: a model's own read also answers `path only`, sends no bytes,
        // reports `coverage=unknown`, and records nothing as seen.
        let own = crate::tools::done(&read, &call(name, ""));
        assert_eq!((own.text.as_str(), own.status), (said, Status::Ok));
        assert!(!own.text.contains("SENTINEL"), "{}", own.text);
        assert_eq!(own.receipt.coverage, Coverage::Unknown);
        seen.recorded(CallId(9));
        let canon = std::fs::canonicalize(tree.join(name)).map_err(|e| e.to_string())?;
        assert!(
            seen.read(AgentId::MAIN, &canon).is_none(),
            "{name} was marked seen"
        );
    }
    Ok(())
}
