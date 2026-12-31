//! A refusal under the head of the call it refused (#558):
//!
//! ```text
//! ● Edit(src/config.rs)
//!   ⎿ ✗ refused at pre-tool by rule guidelines-first
//!     owes  a read of docs/rust.md, reported by the harness
//!     rule  .writfold/guards/guidelines-first.toml
//!     next: read docs/rust.md
//! ```
//!
//! The parts are the fields the host took from Core's judged rows; none is
//! cut out of the sentence. A part that is missing is not invented: Core's
//! whole sentence is printed where `owes` would be. A refusal's parts are
//! never folded or cut; a long part wraps under its own text. The head over
//! them folds as every call's does (#1310). It always ends in
//! one `next:` row.
use crate::cells::Room;
use crate::cells::{Look, rows};
use crate::{
    goal,
    layout::fold,
    line::{Line, Tone},
    scene::{Block, Refusal},
};
use writfold_harness::{engine::STOP_LIMIT, site::Parts};

/// `2nd`, `3rd`, `4th`: how often the same call was refused.
fn ordinal(times: u32) -> String {
    let suffix = match (times % 100, times % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{times}{suffix}")
}

/// The first row's words: what was refused, by which rule, and, for
/// something owed that was shown before, that it was.
fn first(refusal: &Refusal) -> String {
    let mut text = format!("✗ refused at {}", refusal.site);
    let parts = refusal.parts.as_ref();
    if let Some(rule) = parts.and_then(|parts| parts.rule.as_deref()) {
        text.push_str(&format!(" by rule {rule}"));
    }
    if let Some(Parts {
        deny: false, times, ..
    }) = parts.filter(|parts| parts.times > 1)
    {
        text.push_str(&format!(" · {} time, the same call", ordinal(*times)));
    }
    text
}

/// A refusal block's rows.
/// Core's sentence for what is owed can carry its own `; next: …` clause.
/// The next step has its own row, so the clause is cut from the text above
/// it; a `(rule: …)` tail after it stays.
pub fn without_next(text: &str) -> String {
    let Some(start) = text.find("; next: ") else {
        return text.to_owned();
    };
    let tail = text
        .get(start..)
        .and_then(|rest| rest.find(" (rule: "))
        .map_or("", |at| text.get(start.saturating_add(at)..).unwrap_or(""));
    format!("{}{tail}", text.get(..start).unwrap_or(text))
}

pub(crate) fn lines(block: &Block, room: Room, form: fold::Form) -> Vec<Line> {
    let Some(refusal) = block.refusal.as_ref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let rule = (refusal.parts.as_ref()).and_then(|parts| parts.rule.as_deref());
    if rule == Some(goal::REFUSAL) {
        goal_end(&mut out, refusal, room, form);
        return out;
    }
    // The last line of a rule's refusal may name the open goal (#1600).
    let (reason, too) = match refusal.reason.rsplit_once('\n') {
        Some((reason, last)) if last.starts_with(goal::TOO) => (reason, Some(last)),
        _ => (refusal.reason.as_str(), None),
    };
    if let Some(parts) = refusal.parts.as_ref().filter(|parts| parts.carried) {
        // Said whole when the turn that brought it in ended; a repeat is
        // one row (#916).
        let what = refusal.fix.as_deref().or(parts.owes.as_deref());
        let rule = (parts.rule.as_ref()).map_or_else(String::new, |rule| format!(" ({rule})"));
        let text = format!("✗ still owed: {}{rule}", what.unwrap_or(&refusal.reason));
        let look = Look::new("", "  ", Tone::Faint, Tone::Bad);
        rows(&mut out, look, &text, room);
        return out;
    }
    let nested = refusal.head.is_some();
    if let Some(head) = &refusal.head {
        fold::call_head(&mut out, ("● ", Tone::Bad), head, room, form);
    }
    let (lead, indent) = if nested {
        ("  ⎿ ", "    ")
    } else {
        ("", "  ")
    };
    let rest = format!("{indent}  ");
    rows(
        &mut out,
        Look::new(lead, &rest, Tone::Faint, Tone::Bad),
        &first(refusal),
        room,
    );
    let parts = refusal.parts.as_ref();
    let owes = parts.and_then(|parts| parts.rule.as_ref().zip(parts.owes.as_ref()));
    let (label, text) = match owes {
        Some((_, owes)) => (format!("{indent}owes  "), without_next(owes)),
        None => (indent.to_owned(), without_next(reason)),
    };
    named(&mut out, (&label, indent), Tone::Plain, &text, room);
    if let Some(file) = parts.and_then(|parts| parts.file.as_ref()) {
        let label = format!("{indent}rule  ");
        named(&mut out, (&label, indent), Tone::Dim, file, room);
    }
    if let Some(too) = too {
        named(&mut out, (indent, indent), Tone::Dim, too, room);
    }
    let fallback;
    let fix = match refusal
        .fix
        .as_deref()
        .map(str::trim)
        .filter(|fix| !fix.is_empty())
    {
        Some(fix) => fix,
        None => {
            fallback = match parts.and_then(|p| p.file.as_deref()) {
                Some(file) => format!("read {file}, or change the call"),
                None if refusal.site == "stop" => {
                    "finish what is owed above, then end the turn".to_owned()
                }
                None => "change the call, or check the rule above".to_owned(),
            };
            &fallback
        }
    };
    let label = format!("{indent}next: ");
    named(&mut out, (&label, indent), Tone::Warn, fix, room);
    out
}

/// A goal's own refusal is no fault of anyone's: one quiet row of the
/// harness and why. The pager shows the note the agent got with it.
fn goal_end(out: &mut Vec<Line>, refusal: &Refusal, room: Room, form: fold::Form) {
    let parts = refusal.parts.as_ref();
    let ends = parts.map_or(0, |parts| parts.times);
    let head = format!("◆ Goal still open: the agent goes on · early end {ends} of {STOP_LIMIT}");
    rows(
        out,
        Look::new("", "  ", Tone::Host, Tone::Plain),
        &head,
        room,
    );
    let why = parts
        .and_then(|parts| parts.owes.as_deref())
        .unwrap_or_default();
    named(out, ("  ⎿ ", "    "), Tone::Faint, why, room);
    if form == fold::Form::Whole {
        let fix = refusal.fix.as_deref().unwrap_or_default();
        named(out, ("    ", "    "), Tone::Dim, &refusal.reason, room);
        named(out, ("    next: ", "    "), Tone::Dim, fix, room);
    }
}

/// A part under its name. The indent before the name is the layout's; the
/// name is words, and a copy keeps it.
fn named(out: &mut Vec<Line>, (label, indent): (&str, &str), tone: Tone, text: &str, room: Room) {
    let hang = " ".repeat(label.chars().count());
    let mut look = Look::new(label, &hang, tone, tone);
    look.chrome = indent.len();
    rows(out, look, text, room);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Scene;
    use writfold_harness::{event::View, id::AgentId, site::Site};

    #[test]
    fn the_next_clause_is_cut_and_a_rule_tail_stays() {
        assert_eq!(without_next("a read; next: do it"), "a read");
        assert_eq!(
            without_next("owes: a read; next: do it (rule: r.toml)"),
            "owes: a read (rule: r.toml)"
        );
        assert_eq!(without_next("no clause"), "no clause");
    }

    #[test]
    fn a_refusal_without_a_fix_gives_an_actionable_next_row_never_none_named() {
        let mut scene = Scene::default();
        scene.apply(&View::Refused {
            agent: AgentId::MAIN,
            call: None,
            site: Site::PreTool,
            reason: "running outside the sandbox needs approval".to_owned(),
            fix: None,
            head: Some(("run".to_owned(), "gh pr create".to_owned())),
            parts: None,
        });
        let block = &scene.blocks[0];
        let room = Room {
            draw: crate::cells::Draw::Full,
            width: 80,
            measure: |_| 1,
        };
        let rendered: String = lines(block, room, fold::Form::Folded)
            .into_iter()
            .map(|l| l.text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!rendered.contains("none named"), "{rendered}");
        assert!(
            rendered.contains("next: change the call, or check the rule above"),
            "{rendered}"
        );
    }
}
