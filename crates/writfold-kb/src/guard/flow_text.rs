//! The text generated from flows (#721, RFC 2026-12-19-flows): per row, the
//! effect it guards, what it owes and the row's `say`. A pure function of
//! the rows and the definitions they name (a skill's instruction file), so
//! the same files give the same bytes. `kb flow show [ID]` prints it, the
//! session-start packet and a child's start carry it, and
//! `kb flow show --check FILE` compares the block between its markers.
use super::flow::{self, Flow, Row};
use super::rules::Require;
use crate::workspace::Workspace;
use std::path::Path;

/// The markers of the block a project may repeat in its instructions file.
pub const BEGIN: &str = "<!-- writfold flow -->";
pub const END: &str = "<!-- /writfold flow -->";

/// The column lines are wrapped at.
const WIDTH: usize = 76;

/// Every flow of the KB root and of the repository above `cwd`, in file
/// order, and the problems of those that did not read.
pub fn flows(ws: &Workspace, cwd: &Path) -> Vec<Flow> {
    let mut out = Vec::new();
    for (dir, shown) in super::rules::dirs(&ws.root, cwd) {
        let (flows, dir_shown) = flow::beside(&dir, &shown);
        out.extend(flow::load(&flows, &dir_shown).0);
    }
    out
}

fn owes(ws: &Workspace, cwd: &Path, q: &Require) -> String {
    match q {
        Require::RunCurrent => "a current run".into(),
        Require::GatesMet => "the run's gates met".into(),
        Require::StepMet => "the current step met".into(),
        Require::StepSettled => "the current step settled".into(),
        Require::PlanFresh => "a fresh plan".into(),
        Require::ClosedWhenDone => "the finished run closed".into(),
        Require::SitesWhole => "a whole session (every site left its mark)".into(),
        Require::CheckpointFresh => "a checkpoint that covers the work".into(),
        Require::Published => "the KB published".into(),
        Require::DeliveryReady(None) => "delivery ready".into(),
        Require::DeliveryReady(Some(mode)) => format!("delivery ready ({mode})"),
        Require::Prepared(profile) => format!("an invocation prepared from {profile}"),
        Require::Gate(id) => format!("the gate {id} met"),
        Require::RecordSettled(id) => format!("the settled record {id}"),
        Require::Never => "nothing: it is always refused".into(),
        Require::Saw(kind, pattern, qual) => {
            let skill = (format!("{kind:?}") == "Skill").then_some(pattern.as_str());
            match skill {
                Some(id) => match super::skill_decl::declared(&ws.root, cwd, id) {
                    super::skill_decl::Decl::Declared {
                        file: Some((_, rel)),
                        ..
                    } => {
                        format!("the skill {id} (read {rel} whole)")
                    }
                    _ => format!("the skill {id}"),
                },
                None => match qual {
                    super::rules::SawQual::Whole => format!("a whole read of {pattern}"),
                    super::rules::SawQual::Ok => {
                        format!("a passing shell call matching `{pattern}` (exit 0)")
                    }
                    super::rules::SawQual::Plain => format!(
                        "a {} call matching `{pattern}`",
                        format!("{kind:?}").to_lowercase()
                    ),
                },
            }
        }
    }
}

/// Patterns with `!` exclusions, as a reader says them: `a, b, not c`.
fn pats(list: &[String]) -> String {
    let (out, not): (Vec<&String>, Vec<&String>) = list.iter().partition(|p| !p.starts_with('!'));
    let mut text = out
        .iter()
        .map(|p| p.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if !not.is_empty() {
        let ex: Vec<&str> = not.iter().map(|p| p.trim_start_matches('!')).collect();
        if !text.is_empty() {
            text.push_str(", ");
        }
        text.push_str(&format!("not {}", ex.join(", ")));
    }
    text
}

/// `command_has` and `command_lacks`: what the command must hold, or must
/// not, for the row to judge it.
fn words(rule: &super::rules::Rule) -> String {
    let mut out = String::new();
    if !rule.words.has.is_empty() {
        out.push_str(&format!(" with {}", rule.words.has.join(" or ")));
    }
    if !rule.words.lacks.is_empty() {
        out.push_str(&format!(" unless it has {}", rule.words.lacks.join(" or ")));
    }
    out
}

/// Where a `saw:` requirement looks, when the row does not use the defaults.
fn looks(rule: &super::rules::Rule) -> String {
    use super::rules::{By, Since};
    if !rule.require.iter().any(|q| matches!(q, Require::Saw(..))) {
        return String::new();
    }
    let since = match rule.saw_since {
        Since::Session => Some("in the whole session, not only since the context was last cut"),
        Since::Cut => None,
    };
    let by = match rule.saw_by {
        By::Session => Some("by anyone in the session"),
        By::Actor => None,
    };
    let said: Vec<&str> = [by, since].into_iter().flatten().collect();
    match said.is_empty() {
        true => String::new(),
        false => format!(" (seen {})", said.join(", ")),
    }
}

fn effect(rule: &super::rules::Rule) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !rule.commands.is_empty() {
        let cmds: Vec<String> = rule.commands.iter().map(|c| c.join(" ")).collect();
        parts.push(format!("{}{}", cmds.join(", "), words(rule)));
    }
    let kinds: Vec<String> = rule
        .kinds
        .iter()
        .map(|k| format!("{k:?}").to_lowercase())
        .collect();
    if !kinds.is_empty() {
        let what = match rule.paths.is_empty() {
            true => format!("a {}", kinds.join(" or ")),
            false => format!("a {} to {}", kinds.join(" or "), pats(&rule.paths)),
        };
        parts.push(what);
    }
    if !rule.tools.is_empty() {
        parts.push(rule.tools.join(", "));
    }
    if !rule.spawns.is_empty() {
        parts.push(format!("a spawn of {}", pats(&rule.spawns)));
    }
    if rule.kinds.is_empty() && !rule.paths.is_empty() {
        parts.push(format!("a call to {}", pats(&rule.paths)));
    }
    match parts.is_empty() {
        true => "any call".into(),
        false => parts.join("; "),
    }
}

/// Where a stop row is judged: any turn's end, or the end of a turn that did
/// what its scope keys name (#754).
fn turn(rule: &super::rules::Rule) -> String {
    if !rule.scoped() {
        return format!("at the end of a turn{}", agents(rule));
    }
    let only_writes = rule.kinds == [writfold_core::rulescope::kind::Kind::Write]
        && rule.tools.is_empty()
        && rule.commands.is_empty()
        && rule.spawns.is_empty();
    let did = match (only_writes, rule.paths.is_empty()) {
        (true, true) => "wrote".to_owned(),
        (true, false) => format!("wrote to {}", pats(&rule.paths)),
        (false, _)
            if rule.kinds.is_empty()
                && rule.tools.is_empty()
                && rule.commands.is_empty()
                && rule.spawns.is_empty() =>
        {
            "made a call".to_owned()
        }
        (false, _) => format!("made {}", effect(rule)),
    };
    let by = agents(rule);
    match rule.repos.is_empty() {
        true => format!("at the end of a turn{by} that {did}"),
        false => format!(
            "at the end of a turn{by} that {did} in {}",
            pats(&rule.repos)
        ),
    }
}

/// ` of worker, not main`: the actors a stop row binds; empty for every one.
fn agents(rule: &super::rules::Rule) -> String {
    match rule.agents.is_empty() {
        true => String::new(),
        false => format!(" of {}", pats(&rule.agents)),
    }
}

fn line(ws: &Workspace, cwd: &Path, row: &Row) -> String {
    let rule = &row.rule;
    let needs: Vec<String> = rule.require.iter().map(|q| owes(ws, cwd, q)).collect();
    let mut head = if row.before {
        let repos = match rule.repos.is_empty() {
            true => String::new(),
            false => format!(" in {}", pats(&rule.repos)),
        };
        format!(
            "- before {}{repos}: {}{}",
            effect(rule),
            needs.join("; "),
            looks(rule)
        )
    } else {
        format!("- {}: {}", turn(rule), needs.join("; "))
    };
    if row.before && rule.action == writfold_core::guard::Action::Ask {
        head.push_str(" (asked otherwise)");
    }
    head.push('.');
    if !row.say.is_empty() {
        head.push(' ');
        head.push_str(&row.say);
    }
    wrap(&head)
}

/// Wrap at [`WIDTH`], continuation lines indented two spaces.
fn wrap(text: &str) -> String {
    let mut out = String::new();
    let mut width = 0;
    for word in text.split_whitespace() {
        let len = word.chars().count();
        if width > 0 && width + 1 + len > WIDTH {
            out.push_str("\n  ");
            width = 2;
        } else if width > 0 {
            out.push(' ');
            width += 1;
        }
        out.push_str(word);
        width += len;
    }
    out
}

/// The text of the flows (all, or the one named), in the RFC's form;
/// empty when there is none.
pub fn show(ws: &Workspace, cwd: &Path, only: Option<&str>) -> String {
    let mut out = String::new();
    for f in flows(ws, cwd) {
        if only.is_some_and(|id| id != f.id) {
            continue;
        }
        match f.title.is_empty() {
            true => out.push_str(&format!("flow {}\n", f.id)),
            false => out.push_str(&format!("flow {}: {}\n", f.id, f.title)),
        }
        for row in &f.rows {
            out.push_str(&line(ws, cwd, row));
            out.push('\n');
        }
    }
    out
}

/// The block between the markers of `file`'s text, trimmed of the newline
/// around it; `None` when there is no complete block.
pub fn block(text: &str) -> Option<&str> {
    let start = text.find(BEGIN)? + BEGIN.len();
    let end = start + text[start..].find(END)?;
    Some(text[start..end].trim_matches('\n'))
}

/// Whether the block in `text` is the generated bytes: `None` when there is
/// no block, else whether it equals `generated`.
pub fn same(text: &str, generated: &str) -> Option<bool> {
    block(text).map(|b| b == generated.trim_end_matches('\n'))
}
