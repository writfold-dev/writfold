//! A stop rule's scope (RFC 2026-12-19-stop-scope): whether the stopping
//! actor, or one it started, made a call the rule's scope keys take.

use super::Fact;
use super::require::Ledger;

/// Whose a ledger line is, for a stop rule's scope: the stopping actor's
/// or one it started (`Within`), another actor's (`Outside`), or an actor
/// whose place the host did not tell (`Untold`).
#[derive(Clone, Copy)]
pub enum Whose {
    Within,
    Outside,
    Untold,
}

/// The answer a ledger line carries for one stop rule: its scope took the
/// call, it did not, or the line does not answer (it was written before
/// the rule had its present keys, or the call could not be read).
#[derive(Clone, Copy)]
pub enum Scoped {
    Takes,
    Apart,
    Doubt,
}

/// Whether a line leaves the answer open: a `Within` line that does not
/// answer, or an `Untold` line that does not say it is apart.
fn is_doubt(whose: Whose, scoped: Scoped) -> bool {
    match whose {
        Whose::Within => matches!(scoped, Scoped::Doubt),
        Whose::Outside => false,
        Whose::Untold => !matches!(scoped, Scoped::Apart),
    }
}

/// Whether a stop rule's scope took a call the stopping actor, or one it
/// started, made (RFC 2026-12-19-stop-scope): [`crate::account::search`]
/// over the lines. Met when some `Within` line `Takes`; unmet only when the
/// ledger was read whole and no line is a doubt; otherwise unknown.
pub fn stop_scope(ledger: Ledger, lines: &[(Whose, Scoped)]) -> Fact {
    let mut found = false;
    let mut doubt = false;
    let mut i = 0;
    while i < lines.len() {
        let (whose, scoped) = lines[i];
        if matches!(whose, Whose::Within) && matches!(scoped, Scoped::Takes) {
            found = true;
        }
        if is_doubt(whose, scoped) {
            doubt = true;
        }
        i += 1;
    }
    crate::account::search(matches!(ledger, Ledger::Whole) && !doubt, found)
}

/// Whether a stop rule is judged at this stop: a rule without scope keys
/// (`keyed` false) always is; with them, unless the scope fact is unmet.
pub fn in_stop_scope(keyed: bool, scope: Fact) -> bool {
    if !keyed {
        return super::applies(Fact::Met, Fact::Unmet);
    }
    super::applies(scope, Fact::Unmet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_scope_is_a_search_over_the_actors_own_lines() {
        let takes = (Whose::Within, Scoped::Takes);
        let apart = (Whose::Within, Scoped::Apart);
        let doubt = (Whose::Within, Scoped::Doubt);
        let other = (Whose::Outside, Scoped::Takes);
        assert!(matches!(stop_scope(Ledger::Whole, &[]), Fact::Unmet));
        assert!(matches!(
            stop_scope(Ledger::Whole, &[apart, other]),
            Fact::Unmet
        ));
        assert!(matches!(stop_scope(Ledger::Whole, &[doubt]), Fact::Unknown));
        assert!(matches!(
            stop_scope(Ledger::Partial, &[apart]),
            Fact::Unknown
        ));
        assert!(matches!(
            stop_scope(Ledger::Partial, &[doubt, takes]),
            Fact::Met
        ));
        assert!(matches!(
            stop_scope(Ledger::Whole, &[(Whose::Untold, Scoped::Takes)]),
            Fact::Unknown
        ));
        assert!(matches!(
            stop_scope(Ledger::Whole, &[(Whose::Untold, Scoped::Apart)]),
            Fact::Unmet
        ));
        assert!(in_stop_scope(false, Fact::Unmet));
        assert!(!in_stop_scope(true, Fact::Unmet));
        assert!(in_stop_scope(true, Fact::Unknown) && in_stop_scope(true, Fact::Met));
    }
}
