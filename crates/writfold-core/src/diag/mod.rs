//! Lint exit decision kernel (#1404): whether a report's error and warning
//! counts block (exit 2). Translated and proved (`proofs/Writfold/Walk.lean`).
//! All diagnostic formatting, span, and report types live in
//! `writfold_sources::diag` so wording edits do not touch `writfold-core`.

/// Whether a lint blocks (exit 2): any error, or any warning under
/// `--deny-warnings`. Translated and proved (`proofs/Writfold/Walk.lean`).
pub fn blocks(errors: usize, warnings: usize, deny: bool) -> bool {
    errors > 0 || (deny && warnings > 0)
}

#[cfg(test)]
mod tests {
    use super::blocks;

    #[test]
    fn blocks_matches_error_and_deny_rules() {
        assert!(!blocks(0, 0, false));
        assert!(!blocks(0, 3, false));
        assert!(blocks(0, 1, true));
        assert!(blocks(1, 0, false));
        assert!(blocks(1, 2, true));
    }
}
