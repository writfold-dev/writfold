//! What a prompt looks like where no terminal draws it.
use super::*;

/// A prompt printed without a terminal goes through the same writer as a
/// painted row (#1461): a tab is spaces, an ESC is named, and no tab cell
/// and no escape is in what is written. The request holds both as they were.
#[test]
fn a_printed_prompt_holds_no_tab_cell_and_no_escape() -> TestResult {
    let (_dir, kb, run) = world("printed")?;
    let (base, seen) = serve(vec![TEXT])?;
    let prompt = "why\tdoes \u{1b}[31mthis fail";
    let (text, code) = asked(&kb, &run, &base, Some(KEY), prompt)?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("why    does \\x1b[31mthis fail"), "{text:?}");
    let acted = |c: char| c == '\u{1b}' || ('\u{fdd0}'..='\u{fdd3}').contains(&c);
    assert!(!text.contains(acted), "{text:?}");
    let sent = seen.lock().map(|l| l.join("\n")).unwrap_or_default();
    assert!(sent.contains("why\\tdoes \\u001b[31mthis fail"), "{sent}");
    Ok(())
}
