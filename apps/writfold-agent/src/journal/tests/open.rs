//! Opening a journal (#849): one writer, a cut line removed, and where the
//! session stood.
use super::*;

fn stood(tree: &str) -> Stood {
    Stood {
        tree: tree.into(),
        run: "run-1".into(),
        head: Some("4f2a91c0000".into()),
        branch: None,
        policy: "sha256:ab".into(),
    }
}

/// What a crash left of a line is cut off when the journal is opened, so
/// what is appended after it is read back, and opening it twice more finds
/// it whole. A cut in the middle of a character is a cut line too.
#[test]
fn a_torn_line_is_cut_off_before_anything_is_appended() -> TestResult {
    for torn in [
        &b"{\"applied\":{\"tick"[..],
        b"{\"applied\":{\"prompt\":\"caf\xc3",
    ] {
        let (_dir, at) = scratch("torn")?;
        let (mut first, none) = opened(&at)?;
        assert!(none.is_none());
        first.applied(&Event::Tick { now_ms: 1 })?;
        drop(first);
        let mut bytes = std::fs::read(&at).map_err(|e| e.to_string())?;
        bytes.extend_from_slice(torn);
        std::fs::write(&at, bytes).map_err(|e| e.to_string())?;
        let (mut second, held) = opened(&at)?;
        assert!(held.is_some_and(|read| read.torn && read.events.len() == 1));
        second.applied(&Event::Tick { now_ms: 2 })?;
        drop(second);
        let (_third, held) = opened(&at)?;
        let held = held.ok_or("no journal")?;
        assert!(!held.torn);
        assert_eq!(
            held.events,
            [Event::Tick { now_ms: 1 }, Event::Tick { now_ms: 2 }]
        );
    }
    Ok(())
}

/// One journal has one writer: a second open is refused, and so is the
/// list's look at it, until the first is let go.
#[test]
fn a_held_journal_is_refused_until_it_is_let_go() -> TestResult {
    let (_dir, at) = scratch("held")?;
    let (first, _) = opened(&at)?;
    assert_eq!(FileJournal::open(&at).err(), Some(Refused::Held));
    assert_eq!(peek(&at).err(), Some(Refused::Held));
    drop(first);
    assert!(peek(&at).is_ok());
    opened(&at).map(|_| ())
}

/// A command being started holds a copy of every open file; the lock goes
/// with the journal and not with the last copy.
#[test]
fn a_copy_of_the_open_file_does_not_keep_the_lock() -> TestResult {
    let (_dir, at) = scratch("copy")?;
    let (first, _) = opened(&at)?;
    let copy = first.log.file().map_err(|e| e.to_string())?;
    drop(first);
    assert!(peek(&at).is_ok());
    let again = opened(&at).map(|_| ());
    drop(copy);
    again
}

/// Where a session stands is written once until it changes, survives an
/// open, and says what moved since.
#[test]
fn where_it_stood_is_kept_and_compared() -> TestResult {
    let (_dir, at) = scratch("stood")?;
    let (mut journal, _) = opened(&at)?;
    let here = stood("/w");
    journal.stand(here.clone())?;
    journal.stand(here.clone())?;
    drop(journal);
    let (mut journal, read) = opened(&at)?;
    assert_eq!(
        read.and_then(|read| read.stood().cloned()),
        Some(here.clone())
    );
    journal.stand(here.clone())?;
    let text = std::fs::read_to_string(&at).map_err(|e| e.to_string())?;
    assert_eq!(text.lines().count(), 1, "{text}");
    assert_eq!(
        text.lines().next().and_then(Stood::first),
        Some(here.clone())
    );
    let now = Stood {
        head: Some("99999990000".into()),
        branch: Some("main".into()),
        policy: "sha256:cd".into(),
        ..here.clone()
    };
    assert!(here.moved(&here).is_empty());
    assert_eq!(
        now.moved(&here),
        [
            "while it was closed the branch moved: none → main",
            "while it was closed HEAD moved: 4f2a91c → 9999999",
            "while it was closed the policy changed: the session runs under it as it is now",
        ]
    );
    Ok(())
}

/// #1466: `Event::Prompt` persists its `blocks` array when non-empty and omits
/// `"blocks"` when empty for backward compatibility.
#[test]
fn a_prompt_with_paste_blocks_round_trips_through_journal() -> TestResult {
    use writfold_harness::event::PasteBlock;
    let body = "line 1\nline 2\nline 3\nline 4\nline 5\nline 6\nline 7";
    let text = format!("inspect:\n{body}\nthanks");
    let from = "inspect:\n".len();
    let prompt = Event::Prompt {
        agent: AgentId::MAIN,
        text,
        blocks: vec![PasteBlock {
            from,
            to: from + body.len(),
            number: 1,
            edited: true,
        }],
    };
    let line = codec::applied(&prompt).to_string();
    assert!(line.contains("\"blocks\""), "{line}");
    assert_eq!(decode::line(&line)?, decode::Line::Applied(prompt));

    let plain = Event::Prompt {
        agent: AgentId::MAIN,
        text: "no pastes".into(),
        blocks: Vec::new(),
    };
    let plain_line = codec::applied(&plain).to_string();
    assert!(!plain_line.contains("\"blocks\""), "{plain_line}");
    assert_eq!(decode::line(&plain_line)?, decode::Line::Applied(plain));
    Ok(())
}
