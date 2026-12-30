//! `saw:skill:<id>` of a declared skill (RFC 2026-12-19-skill-load-witness):
//! met only by a load line whose digest is that of the declared bytes now,
//! or by a whole read of the declared instruction file at that digest, by
//! the judged actor since the cut. The decision is the proved
//! [`writfold_core::guard::require::load_fact`] over
//! [`writfold_core::guard::require::load_counts`]; this module reads the
//! ledger lines and is tested. An undeclared skill returns `None` and is
//! judged by name, as before.
use super::Owed;
use super::saw::{Seen, looked, state};
use crate::guard::event::Kind;
use crate::guard::ledger::Line;
use crate::guard::rules::{By, Since};
use crate::guard::skill_decl::{Decl, declared};
use crate::guard::witness::{self, Ask, Witness};
use writfold_core::guard::Fact;
use writfold_core::guard::require::{Declared, Digest, Entry, Ledger, load_counts, load_fact};

/// How a line's digest stands against the declared one.
fn digest(line: &Line, now: &str) -> Digest {
    match line.digest.as_deref() {
        None => Digest::Absent,
        Some(d) if d == now => Digest::Same,
        Some(_) => Digest::Differs,
    }
}

/// Whether the judged actor's loads, or a whole read, witness the skill.
fn witnessed(seen: &Seen, id: &str, now: &str, file: Option<&str>, keys: (Since, By)) -> bool {
    let Some(read) = seen.ledger() else {
        return false;
    };
    let ask = |kind, pattern| Ask {
        kind,
        pattern,
        since: keys.0,
        by: keys.1,
        actor: &seen.who.actor,
        whole: true,
        ok: false,
    };
    let loaded = witness::judged(&read.lines, &ask(Kind::Skill, id))
        .filter(|l| l.subject == id)
        .any(|l| load_counts(Declared::Declared, Entry::Load(digest(l, now))));
    let read_whole = file.is_some_and(|f| {
        let found = witness::find(&read.lines, &ask(Kind::FileRead, f), &witness::digest_now);
        found == Witness::Current
            && load_counts(Declared::Declared, Entry::Read(Digest::Same, true))
    });
    loaded || read_whole
}

/// The fact and its text for a declared skill; `None` when undeclared.
pub(super) fn owed(seen: &Seen, id: &str, keys: (Since, By)) -> Option<Owed> {
    let what = format!("a load of the skill {id}");
    let decl = declared(&seen.kb, &seen.cwd, id);
    let (declared_now, now, file) = match &decl {
        Decl::Undeclared => return None,
        Decl::Unreadable(why) => {
            let text = format!(
                "cannot tell whether the harness reported {what}: the skill's declared text cannot be read ({why})"
            );
            return Some(Owed::of(
                load_fact(Declared::Unreadable, Ledger::Whole, false),
                text,
            ));
        }
        Decl::Declared { digest, file } => (Declared::Declared, digest.as_str(), file.as_ref()),
    };
    // A harness that does not report skill events can still meet it by a
    // whole read.
    let (mut ledger, mut why) = state(seen, (Kind::Skill, false), &what);
    if matches!(ledger, Ledger::Unreported) && file.is_some() {
        (ledger, why) = state(seen, (Kind::FileRead, true), &what);
    }
    let found = !matches!(
        ledger,
        Ledger::Unreported | Ledger::None | Ledger::Unreadable
    ) && witnessed(seen, id, now, file.map(|(p, _)| p.as_str()), keys);
    let partial = matches!(ledger, Ledger::Partial);
    let unreadable = matches!(ledger, Ledger::Unreadable);
    let fact = load_fact(declared_now, ledger, found);
    let next = match file {
        Some((_, written)) => format!(
            "read {written} whole through the harness's read tool, or load the skill {id} through the harness's skill tool"
        ),
        None => format!("load the skill {id} through the harness's skill tool"),
    };
    let at = looked(keys.0, keys.1, &seen.who.actor);
    let text = match fact {
        Fact::Unmet => format!(
            "owed: skill {id} at {now}, {at}; the harness has reported no load of those bytes and no whole read of them; next: {next}"
        ),
        Fact::Unknown if partial => format!(
            "cannot tell whether the harness reported {what}: the session ledger is partial ({why}); next: {next}"
        ),
        Fact::Unknown if unreadable => format!(
            "cannot tell whether the harness reported {what}: cannot read the session ledger ({why})"
        ),
        // The other states' reasons already say what cannot be told.
        Fact::Unknown => why,
        _ => String::new(),
    };
    Some(Owed::of(fact, text))
}
