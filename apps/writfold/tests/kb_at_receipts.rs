//! `--at COMMIT` and committed check receipts (#43, law A): a receipt in
//! the KB's files at a commit was judged against the cited source as it
//! was when checked, not at that commit, so an answer as of the commit
//! shows no verdict from it, where today's answer shows the receipt's.
mod checker;
mod own_home;

use checker::receipts::{self, commit, max_age};
use checker::{Result, kb, world};

const TOKEN: &str = "⟦cite kind=src depot=main path=lib/fresh.c L=3-9 want=fresh⟧";

#[test]
fn a_committed_receipt_gives_no_verdict_as_of_a_commit() -> Result {
    let w = world("at-receipt", &[TOKEN], false)?;
    max_age(&w, Some("7d"))?;
    receipts::write(&w, "a.json", -60, &[(TOKEN, "changed")], "acme-src")?;
    commit(&w, "receipt")?;
    let lines: [&[&str]; 3] = [
        &["brief", "notes"],
        &["brief", "--all"],
        &["context", "project:notes"],
    ];
    for args in lines {
        let (now, _) = kb(&w, args, &[])?;
        assert!(now.contains("!changed !recorded"), "{args:?}: {now}");
    }
    // The same files as of HEAD: the receipt is there, its verdict is not
    // shown. Removing the check in `Session::shown` fails here.
    for args in lines {
        let mut at = args.to_vec();
        at.extend(["--at", "HEAD"]);
        let (then, exit) = kb(&w, &at, &[])?;
        assert!(then.contains("index=at"), "{at:?}: {then}");
        assert!(!then.contains("changed"), "{at:?}: {then}");
        assert!(!then.contains("recorded"), "{at:?}: {then}");
        assert!(
            then.contains("no citation verdict is shown"),
            "{at:?}: {then}"
        );
        assert_ne!(exit, 3, "{at:?}: {then}");
    }
    Ok(())
}
