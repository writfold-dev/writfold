use super::*;
use std::time::Duration;

/// Far longer than a write takes.
const WRITTEN: Duration = Duration::from_secs(60);

fn home(name: &str) -> std::io::Result<writfold_runtime::testdir::Dir> {
    writfold_runtime::testdir::Dir::new(&format!("recall-{name}"))
}

#[test]
fn up_goes_to_older_prompts_and_down_comes_back_to_what_was_typed() {
    let mut recall = Recall::off();
    for text in ["one", "two", "three"] {
        recall.remember(text);
    }
    assert_eq!(recall.older("draft").as_deref(), Some("three"));
    assert_eq!(recall.older("ignored").as_deref(), Some("two"));
    assert_eq!(recall.older("").as_deref(), Some("one"));
    assert_eq!(recall.older(""), None, "the oldest is the end");
    assert_eq!(recall.newer().as_deref(), Some("two"));
    assert_eq!(recall.newer().as_deref(), Some("three"));
    assert_eq!(
        recall.newer().as_deref(),
        Some("draft"),
        "then what was typed"
    );
    assert!(!recall.browsing());
    assert_eq!(recall.newer(), None);
}

#[test]
fn a_repeat_a_blank_and_a_secret_are_not_kept() {
    let mut recall = Recall::off();
    for text in [
        "one",
        "one",
        "  ",
        "key sk-abc123def456 here",
        "token=abc",
        "-----BEGIN PRIVATE KEY-----",
        "two",
    ] {
        recall.remember(text);
    }
    assert_eq!(recall.entries, ["one", "two"]);
    assert!(secret_like("use Bearer abcdef"));
    assert!(!secret_like("fix the timeout default"));
}

#[test]
fn the_value_of_a_secret_in_the_environment_is_not_kept() {
    let found = std::env::vars().find(|(name, value)| {
        value.len() >= 8
            && ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"]
                .iter()
                .any(|word| name.to_ascii_uppercase().contains(word))
    });
    if let Some((_, value)) = found {
        assert!(secret_like(&format!("please use {value}")));
    }
}

#[test]
fn prompts_persist_in_a_private_file_and_come_back_in_the_next_session() -> std::io::Result<()> {
    let dir = home("persist")?;
    let mut first = Recall::open(&dir);
    first.remember("fix the timeout\nand the retry");
    first.remember("a secret is sk-live-0123456789");
    first.remember("second");
    assert!(first.pending().is_some_and(|p| p.wait(WRITTEN)));
    let file = dir.join(".config/writfold/history");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&file)
        .map(|m| m.permissions().mode() & 0o777)
        .unwrap_or(0);
    assert_eq!(mode, 0o600);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(!text.contains("sk-live"), "{text}");
    let mut next = Recall::open(&dir);
    assert_eq!(next.older("").as_deref(), Some("second"));
    assert_eq!(
        next.older("").as_deref(),
        Some("fix the timeout\nand the retry")
    );
    Ok(())
}

#[test]
fn a_secret_found_in_the_file_is_dropped_and_the_history_is_capped() -> std::io::Result<()> {
    let dir = home("cap")?;
    let file = dir.join(".config/writfold/history");
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(&dir));
    let mut text = String::from("\"leaked sk-abcdef123456\"\n");
    for n in 0..(CAP + 50) {
        text.push_str(&format!("\"prompt {n}\"\n"));
    }
    let _ = std::fs::write(&file, text);
    let mut recall = Recall::open(&dir);
    assert_eq!(recall.entries.len(), CAP);
    assert!(recall.entries.iter().all(|e| !e.contains("sk-")));
    assert_eq!(
        recall.older("").as_deref(),
        Some(&*format!("prompt {}", CAP + 49))
    );
    // Past twice the cap the file is rewritten to the newest CAP.
    for n in 0..(CAP * 2) {
        recall.remember(&format!("later {n}"));
    }
    assert!(recall.pending().is_some_and(|p| p.wait(WRITTEN)));
    let kept = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .lines()
        .count();
    assert!(kept <= CAP * 2, "{kept}");
    assert_eq!(recall.entries.len(), CAP);
    Ok(())
}

/// A history that cannot be written to for now: a FIFO with no reader holds
/// whoever opens it, as a stalled disk does.
#[test]
fn sending_a_prompt_does_not_wait_for_the_disk_and_the_order_is_kept() -> std::io::Result<()> {
    let dir = home("stalled")?;
    let file = dir.join(".config/writfold/history");
    std::fs::create_dir_all(file.parent().unwrap_or(&dir))?;
    let mut recall = Recall::open(&dir);
    let made = writfold_runtime::testdir::command("mkfifo")
        .arg(&file)
        .status()?;
    assert!(made.success());
    let (sent, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        recall.remember("one");
        recall.remember("two");
        drop(sent.send(recall));
    });
    let recall = heard
        .recv_timeout(Duration::from_secs(20))
        .map_err(std::io::Error::other)?;
    let pending = recall.pending().unwrap_or_default();
    // Leaving waits its short time and no longer.
    assert!(!pending.wait(Duration::from_millis(50)));
    // Open for both, so a writer between two reads loses nothing.
    let mut from = std::io::BufReader::new(
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&file)?,
    );
    let mut read = String::new();
    for _ in 0..2 {
        std::io::BufRead::read_line(&mut from, &mut read)?;
    }
    assert_eq!(read, "\"one\"\n\"two\"\n");
    assert!(pending.wait(WRITTEN));
    Ok(())
}

#[test]
fn a_prompt_with_a_long_paste_is_recalled_now_and_not_written() -> std::io::Result<()> {
    let dir = home("long")?;
    let long = "x".repeat(LONGEST + 1);
    let mut recall = Recall::open(dir.path());
    recall.remember("short");
    recall.remember(&long);
    assert_eq!(recall.older("").as_deref(), Some(long.as_str()));
    if let Some(pending) = recall.pending() {
        assert!(pending.wait(WRITTEN));
    }
    let mut next = Recall::open(dir.path());
    assert_eq!(next.older("").as_deref(), Some("short"));
    Ok(())
}

#[test]
fn a_prompt_is_kept_as_one_and_an_older_line_is_read_as_before() -> std::io::Result<()> {
    let dir = home("prompts")?;
    let file = dir.join(".config/writfold/history");
    std::fs::create_dir_all(file.parent().unwrap_or(&dir))?;
    std::fs::write(&file, "\"/old line\"\n{\"other\":1}\n")?;
    let mut first = Recall::open(&dir);
    first.note_prompt("/quit\nnot a command");
    first.remember("/quit\nnot a command");
    assert!(first.pending().is_some_and(|p| p.wait(WRITTEN)));
    let mut next = Recall::open(&dir);
    assert_eq!(next.older("").as_deref(), Some("/quit\nnot a command"));
    assert!(next.was_prompt("/quit\nnot a command"));
    assert_eq!(next.older("").as_deref(), Some("/old line"));
    assert!(!next.was_prompt("/old line"));
    Ok(())
}
