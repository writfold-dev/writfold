use super::bound::{self, DEFAULT_LINES, HARD_BYTES, HARD_LINES, misfit, range, select};
use super::*;
use writfold_harness::event::{PROMPT_BYTES, within};
use writfold_harness::id::{AgentId, CallId};
use writfold_runtime::testdir::Dir;

#[test]
fn ranges_are_one_based_and_ordered() {
    assert_eq!(range("L5-L9"), Some((5, 5)));
    assert_eq!(range("5-9"), Some((5, 5)));
    assert_eq!(range("L3"), Some((3, 1)));
    assert_eq!(range("9-5"), None);
    assert_eq!(range("0-2"), None);
    assert_eq!(range(""), None);
}

fn claim(bytes: &[u8], args: &str) -> Coverage {
    let Ok((wanted, lines)) = select(bytes, "f", args) else {
        return Coverage::Unknown;
    };
    let slice = bytes.get(wanted.begin..wanted.end).unwrap_or(&[]);
    let text = String::from_utf8_lossy(slice).into_owned();
    coverage(
        cover(bytes, wanted, Some(wanted), bytes.len(), text.as_bytes()),
        lines,
    )
}

#[test]
fn a_range_never_claims_the_whole_file_and_a_gap_stays_a_gap() {
    let file = b"a\nb\nc\n";
    assert_eq!(claim(file, ""), Coverage::Whole);
    assert_eq!(claim(file, "L1-L3"), Coverage::Whole);
    assert_eq!(claim(file, "L2-L3"), Coverage::Partial { left: 1 });
    assert_eq!(claim(file, "L1-L2"), Coverage::Partial { left: 1 });
    assert_eq!(claim(b"a\nb", "L2"), Coverage::Partial { left: 1 });
    assert_eq!(claim(b"", ""), Coverage::Whole);
    // Not UTF-8: the reply the model gets is not those bytes.
    assert_eq!(claim(b"a\n\xff\n", ""), Coverage::Unknown);
}

#[test]
fn a_range_that_is_not_one_or_starts_past_the_end_is_refused_with_a_next_step() {
    assert_eq!(misfit("a.rs", "", 3), None);
    assert_eq!(misfit("a.rs", "L2-L9", 3), None);
    assert_eq!(misfit("a.rs", "L3", 3), None);
    for bad in ["9-5", "L0", "lines 2 to 3", "-"] {
        let why = misfit("a.rs", bad, 3).unwrap_or_default();
        assert!(why.contains("is not a line range"), "{bad}: {why}");
        assert!(why.ends_with("next: read a.rs L1-L3"), "{bad}: {why}");
    }
    let past = misfit("a.rs", "L4-L8", 3).unwrap_or_default();
    assert!(past.contains("has 3 lines"), "{past}");
    assert!(past.ends_with("next: read a.rs L1-L3"), "{past}");
    let empty = misfit("e.rs", "L1", 0).unwrap_or_default();
    assert!(empty.ends_with("next: read e.rs"), "{empty}");
}

#[test]
fn only_a_clean_tracked_file_is_pinned_to_the_commit() -> Result<(), String> {
    let guard = Dir::new("read-pin").map_err(|e| e.to_string())?;
    let tree = guard.to_path_buf();
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(&tree)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .map_err(|e| e.to_string())
            .and_then(|out| {
                (out.status.success())
                    .then_some(())
                    .ok_or_else(|| String::from_utf8_lossy(&out.stderr).into_owned())
            })
    };
    let put =
        |name: &str, text: &str| std::fs::write(tree.join(name), text).map_err(|e| e.to_string());
    git(&["init", "-q"])?;
    put(".gitignore", "secret\n")?;
    put("a.rs", "a\n")?;
    git(&["add", "-A"])?;
    git(&["commit", "-q", "-m", "fixture"])?;
    put("secret", "s\n")?;
    put("new.rs", "n\n")?;
    put("*.rs", "glob\n")?;
    assert_ne!(pinned_at(&tree, "a.rs"), "worktree");
    // Ignored, untracked, and a name that is a pattern: none is in the commit.
    assert_eq!(pinned_at(&tree, "secret"), "worktree");
    assert_eq!(pinned_at(&tree, "new.rs"), "worktree");
    assert_eq!(pinned_at(&tree, "*.rs"), "worktree");
    put("a.rs", "changed\n")?;
    assert_eq!(pinned_at(&tree, "a.rs"), "worktree");
    Ok(())
}

/// A repository with `a.rs` and `src/b.rs` committed, for the cache's tests.
type Git = Box<dyn Fn(&[&str]) -> Result<(), String>>;

fn pinned_fixture(name: &str) -> Result<(Dir, PathBuf, Git), String> {
    let (guard, tree) = dir(name)?;
    let at = tree.clone();
    let git = move |args: &[&str]| -> Result<(), String> {
        Command::new("git")
            .arg("-C")
            .arg(&at)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .map_err(|e| e.to_string())
            .and_then(|out| {
                out.status
                    .success()
                    .then_some(())
                    .ok_or_else(|| String::from_utf8_lossy(&out.stderr).into_owned())
            })
    };
    std::fs::create_dir_all(tree.join("src")).map_err(|e| e.to_string())?;
    std::fs::write(tree.join(".gitignore"), "secret\n").map_err(|e| e.to_string())?;
    std::fs::write(tree.join("a.rs"), "a\n").map_err(|e| e.to_string())?;
    std::fs::write(tree.join("src/b.rs"), "b\n").map_err(|e| e.to_string())?;
    git(&["init", "-q"])?;
    git(&["add", "-A"])?;
    git(&["commit", "-q", "-m", "one"])?;
    Ok((guard, tree, Box::new(git)))
}

#[test]
fn the_cache_answers_as_git_does_with_one_query_a_file() -> Result<(), String> {
    let (_guard, tree, _git) = pinned_fixture("pins")?;
    std::fs::write(tree.join("secret"), "s\n").map_err(|e| e.to_string())?;
    std::fs::write(tree.join("new.rs"), "n\n").map_err(|e| e.to_string())?;
    std::fs::write(tree.join("src/b.rs"), "changed\n").map_err(|e| e.to_string())?;
    let pins = Pins::default();
    for _ in 0..3 {
        for path in ["a.rs", "src/b.rs", "secret", "new.rs", "gone.rs"] {
            assert_eq!(pins.at(&tree, path), pinned_at(&tree, path), "{path}");
        }
    }
    assert_eq!(pins.asked(), 5, "each file is asked of Git once");
    Ok(())
}

#[test]
fn an_outside_edit_is_seen_by_the_very_next_read() -> Result<(), String> {
    let (_guard, tree, _git) = pinned_fixture("pins-edit")?;
    let pins = Pins::default();
    assert_ne!(pins.at(&tree, "a.rs"), "worktree");
    // Same length, so only the stamp can tell.
    std::fs::write(tree.join("a.rs"), "z\n").map_err(|e| e.to_string())?;
    assert_eq!(pins.at(&tree, "a.rs"), "worktree");
    Ok(())
}

#[test]
fn an_outside_commit_is_seen_by_the_very_next_read() -> Result<(), String> {
    let (_guard, tree, git) = pinned_fixture("pins-commit")?;
    let pins = Pins::default();
    let before = pins.at(&tree, "a.rs");
    std::fs::write(tree.join("a.rs"), "z\n").map_err(|e| e.to_string())?;
    assert_eq!(pins.at(&tree, "a.rs"), "worktree");
    git(&["commit", "-q", "-am", "two"])?;
    let after = pins.at(&tree, "a.rs");
    assert_ne!(after, "worktree");
    assert_ne!(after, before, "the pin names the new commit");
    assert_eq!(after, pinned_at(&tree, "a.rs"));
    Ok(())
}

#[test]
fn an_outside_checkout_is_seen_by_the_very_next_read() -> Result<(), String> {
    let (_guard, tree, git) = pinned_fixture("pins-checkout")?;
    git(&["checkout", "-q", "-b", "other"])?;
    std::fs::write(tree.join("a.rs"), "other\n").map_err(|e| e.to_string())?;
    git(&["commit", "-q", "-am", "other"])?;
    let pins = Pins::default();
    let on_other = pins.at(&tree, "a.rs");
    git(&["checkout", "-q", "-"])?;
    // The file's bytes changed back and the branch moved: the old pin is wrong.
    let back = pins.at(&tree, "a.rs");
    assert_ne!(back, on_other);
    assert_eq!(back, pinned_at(&tree, "a.rs"));
    // And a checkout that moves HEAD without touching this file's stamp.
    git(&["checkout", "-q", "other"])?;
    assert_eq!(pins.at(&tree, "a.rs"), pinned_at(&tree, "a.rs"));
    assert_eq!(pins.at(&tree, "src/b.rs"), pinned_at(&tree, "src/b.rs"));
    Ok(())
}

/// What the cache saves (#532): 200 reads of a clean file, asking Git for
/// each (the old way) and once. A measurement: it runs only with
/// `WRITFOLD_MEASURE=1 cargo test -p writfold-agent -- --nocapture reads_with_and_without`.
#[test]
fn reads_with_and_without_the_git_cache() -> Result<(), String> {
    if std::env::var_os("WRITFOLD_MEASURE").is_none() {
        return Ok(());
    }
    let (_guard, tree) = dir("pins-time")?;
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(&tree)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .map_err(|e| e.to_string())
    };
    std::fs::write(tree.join("a.rs"), "a\n").map_err(|e| e.to_string())?;
    git(&["init", "-q"])?;
    git(&["add", "-A"])?;
    git(&["commit", "-q", "-m", "fixture"])?;
    let each = std::time::Instant::now();
    for _ in 0..200 {
        std::hint::black_box(pinned_at(&tree, "a.rs"));
    }
    let each = each.elapsed();
    let pins = Pins::default();
    let once = std::time::Instant::now();
    for _ in 0..200 {
        std::hint::black_box(pins.at(&tree, "a.rs"));
    }
    let once = once.elapsed();
    eprintln!("200 reads: Git each time {each:?}, one query a tree state {once:?}");
    Ok(())
}

#[test]
fn the_selected_bytes_are_exactly_the_lines() -> Result<(), String> {
    let (wanted, lines) = select(b"one\ntwo\nthree\n", "f", "L2-L9")?;
    assert_eq!((wanted.begin, wanted.end), (4, 14));
    assert_eq!((lines.first, lines.returned, lines.total), (2, 2, 3));
    Ok(())
}

fn numbered(count: u64) -> Vec<u8> {
    (1..=count)
        .map(|n| format!("{n}\n"))
        .collect::<String>()
        .into_bytes()
}

#[test]
fn a_read_with_no_range_stops_at_the_default_bound_and_goes_through_cover() -> Result<(), String> {
    let file = numbered(5000);
    let (wanted, lines) = select(&file, "f", "")?;
    assert_eq!(
        (lines.first, lines.returned, lines.total),
        (1, DEFAULT_LINES, 5000)
    );
    assert_eq!(claim(&file, ""), Coverage::Partial { left: 3000 });
    assert_eq!(
        bound::next("f", lines).as_deref(),
        Some("next: read f L2001-L4000")
    );
    assert_eq!(wanted.stop, writfold_core::native::read::Stop::Lines);
    // The last window is the whole remainder, and has no step after it.
    let (_, tail) = select(&file, "f", "L4001-L5000")?;
    assert_eq!(bound::next("f", tail), None);
    // Bytes cut earlier than lines: whole lines only, 256 KiB at most.
    let wide: Vec<u8> = (0..1000)
        .flat_map(|_| [vec![b'x'; 999], vec![b'\n']].concat())
        .collect();
    let (cut, lines) = select(&wide, "w", "")?;
    assert!(
        cut.end <= bound::DEFAULT_BYTES && cut.end % 1000 == 0,
        "{}",
        cut.end
    );
    assert_eq!(cut.stop, writfold_core::native::read::Stop::Bytes);
    assert_eq!(lines.returned, 262);
    Ok(())
}

#[test]
fn an_explicit_range_may_ask_for_more_and_is_refused_past_the_hard_limit() -> Result<(), String> {
    let file = numbered(HARD_LINES + 500);
    let (_, lines) = select(&file, "f", "L1-L5000")?;
    assert_eq!(lines.returned, 5000);
    let (_, lines) = select(&file, "f", &format!("L1-L{HARD_LINES}"))?;
    assert_eq!(lines.returned, HARD_LINES);
    let refused = select(&file, "f", &format!("L1-L{}", HARD_LINES + 1))
        .err()
        .unwrap_or_default();
    assert!(refused.contains("at most 10000"), "{refused}");
    assert!(refused.ends_with("next: read f L1-L10000"), "{refused}");
    // A range past the end of a short file is clamped, not refused.
    assert_eq!(
        select(b"a\nb\n", "f", "L1-L99999").map(|(_, l)| l.returned),
        Ok(2)
    );
    // More bytes than the hard limit is refused with the part that fits.
    let wide: Vec<u8> = (0..2000)
        .flat_map(|_| [vec![b'x'; 999], vec![b'\n']].concat())
        .collect();
    let refused = select(&wide, "w", "L1-L2000").err().unwrap_or_default();
    assert!(
        refused.contains("1048576 bytes") && refused.ends_with("next: read w L1-L1048"),
        "{refused}"
    );
    Ok(())
}

#[test]
fn a_line_longer_than_the_limit_is_refused_with_its_length_never_cut() {
    let mut file = b"short\n".to_vec();
    file.extend(vec![b'y'; bound::DEFAULT_BYTES + 10]);
    file.push(b'\n');
    // The unranged read stops before it; read from it, it is refused.
    assert_eq!(select(&file, "f", "").map(|(_, l)| l.returned), Ok(1));
    assert!(
        select(&file, "f", "L2").is_ok(),
        "an explicit range may take up to the hard limit"
    );
    let huge = [vec![b'z'; HARD_BYTES + 5], b"\n".to_vec()].concat();
    let refused = select(&huge, "g", "").err().unwrap_or_default();
    assert!(
        refused.contains(&format!("line 1 of g is {} bytes", HARD_BYTES + 6)),
        "{refused}"
    );
    assert!(refused.contains("next: run sed -n '1p' g"), "{refused}");
    let mid = [
        b"a\n".to_vec(),
        vec![b'q'; bound::DEFAULT_BYTES + 1],
        b"\n".to_vec(),
    ]
    .concat();
    let refused = select(&mid, "m", "").map(|(_, l)| l.returned);
    assert_eq!(refused, Ok(1));
    let first_long = [vec![b'q'; bound::DEFAULT_BYTES + 1], b"\nb\n".to_vec()].concat();
    let refused = select(&first_long, "m", "").err().unwrap_or_default();
    assert!(
        refused.contains("line 1 of m is 262146 bytes") && refused.ends_with("next: read m L1"),
        "{refused}"
    );
}

fn dir(name: &str) -> Result<(Dir, PathBuf), String> {
    let at = Dir::new(&format!("read-{name}")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(at.join("sub")).map_err(|e| e.to_string())?;
    let canon = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
    Ok((at, canon))
}

fn call(subject: &str, args: &str) -> Call {
    Call {
        net: false,
        shows: Vec::new(),
        id: CallId(9),
        agent: AgentId::MAIN,
        tool: "read".into(),
        kind: Kind::Read,
        subject: subject.into(),
        args: args.into(),
    }
}

#[test]
fn a_directory_is_refused_with_the_search_that_lists_it() -> Result<(), String> {
    let (_guard, tree) = dir("dir")?;
    let read = Read {
        trees: Default::default(),
        tree: tree.clone(),
        seen: crate::seen::Seen::default(),
        retained: Retained::default(),
        pins: Pins::default(),
    };
    let out = read.run(&call("sub", ""), &mut |_| {});
    assert_eq!(out.status, Status::Error);
    assert!(
        out.text.ends_with("next: search {\"paths\":\"sub/\"}"),
        "{}",
        out.text
    );
    Ok(())
}

#[test]
fn a_retained_result_reads_with_its_own_receipt_and_is_never_a_file_witness() -> Result<(), String>
{
    let (_guard, tree) = dir("kept")?;
    let retained = Retained::in_git_dir(&tree.join("git"), "s");
    assert!(retained.keep(CallId(4), &numbered(3000)));
    let seen = crate::seen::Seen::default();
    let read = Read {
        trees: Default::default(),
        tree: tree.clone(),
        seen: seen.clone(),
        retained,
        pins: Pins::default(),
    };
    let out = read.run(&call("result:4", "L5-L7"), &mut |_| {});
    assert_eq!(out.status, Status::Ok);
    assert_eq!(out.text, "5\n6\n7\n");
    assert_eq!(out.receipt.source.as_deref(), Some("result:4#L5-L7"));
    assert_eq!(out.receipt.coverage, Coverage::Partial { left: 2997 });
    seen.recorded(CallId(9));
    // Unranged: bounded, with the step after it.
    let out = read.run(&call("result:4", ""), &mut |_| {});
    assert!(
        out.text.ends_with("next: read result:4 L2001-L3000\n"),
        "{}",
        out.text
    );
    let missing = read.run(&call("result:5", ""), &mut |_| {});
    assert_eq!(missing.status, Status::Error);
    assert!(
        missing.text.contains("is not retained") && missing.text.contains("next: run"),
        "{}",
        missing.text
    );
    Ok(())
}

mod agent;

/// The harness's reads for one prompt, over generated files and orders: the
/// bytes of the files sent stay within the total, no line is cut, and every
/// receipt is what `cover` gives for the bytes returned (#1048).
#[test]
fn the_files_of_a_prompt_stay_within_its_total() -> Result<(), String> {
    let (_guard, tree) = dir("total")?;
    let read = Read {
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
            let out = read.run(&call(&name, &within(left)), &mut |_| {});
            if out.status != Status::Ok {
                assert!(out.text.contains("this prompt are used"), "{}", out.text);
                continue;
            }
            let lines = out.receipt.lines.ok_or("no lines")?;
            let bytes = line
                .len()
                .saturating_mul(usize::try_from(lines.returned).unwrap_or(0));
            sent += bytes;
            assert!(bytes <= left, "{bytes} of {left}");
            assert_eq!(out.text.get(..bytes), file.get(..bytes), "whole lines");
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
        let out = read.run(&call(name, &within(PROMPT_BYTES)), &mut |_| {});
        assert_eq!((out.text.as_str(), out.status), (said, Status::Ok));
        assert_eq!(out.receipt.coverage, Coverage::Unknown);
        // A model's own read is as it was.
        let own = read.run(&call(name, ""), &mut |_| {});
        assert!(own.text.contains("SENTINEL"), "{}", own.text);
    }
    Ok(())
}
