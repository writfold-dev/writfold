//! The checks of a guard rule file ([`super::rules`]). Every check runs
//! and reports at the position of what it judges.
use super::rule_lists::{agents, commands, repos, requirements, strings};
use super::rules::{By, Event, Require, Rule, SCHEMA, Since};
use crate::defs::{Check, Field};
use crate::gate::def_check::{description, globs, schema};
use writfold_core::diag::Report;
use writfold_core::guard::{Action, Mode, Repeat};
use writfold_core::rulescope::kind::Kind;

/// The `kinds` key (#476): a scope key of a pre-tool-use rule and of a
/// stop rule (#754), and not beside `commands` (a command is a shell call
/// already).
fn kinds(c: &mut Check<'_>, commands: Option<&[Vec<String>]>) -> Option<Vec<Kind>> {
    let kinds = super::rule_kinds::read(c)?;
    if !kinds.is_empty() && commands.is_some_and(|k| !k.is_empty()) {
        let span = c.list("kinds").got().map(|l| l.span);
        let why = "`kinds` and `commands` are both set: a command is a shell call".to_owned();
        c.error("value.conflict", span, why)
            .help("use kinds = [\"shell\"] with command_has, or commands alone".into());
        return None;
    }
    Some(kinds)
}

const KEYS: [&str; 21] = [
    "kinds",
    "command_has",
    "command_lacks",
    "spawns",
    "agents",
    "saw_since",
    "saw_by",
    "limit",
    "mode",
    "audit_until",
    "schema",
    "id",
    "event",
    "commands",
    "tools",
    "paths",
    "repos",
    "require",
    "action",
    "description",
    "repeat",
];
const PRE: [&str; 19] = [
    "kinds",
    "command_has",
    "command_lacks",
    "spawns",
    "agents",
    "saw_since",
    "saw_by",
    "schema",
    "id",
    "event",
    "commands",
    "tools",
    "paths",
    "repos",
    "require",
    "action",
    "mode",
    "audit_until",
    "description",
];
const STOP: [&str; 21] = [
    "kinds",
    "command_has",
    "command_lacks",
    "spawns",
    "commands",
    "tools",
    "paths",
    "agents",
    "mode",
    "audit_until",
    "saw_since",
    "saw_by",
    "action",
    "limit",
    "schema",
    "id",
    "event",
    "repos",
    "require",
    "repeat",
    "description",
];

/// `spawns` (#250) and `tools`: with `spawns` and no `tools`, the rule
/// judges the built-in Claude Code spawn tools.
fn spawns_and_tools(c: &mut Check<'_>) -> (Option<Vec<String>>, Option<Vec<String>>) {
    let texts = |c: &mut Check<'_>, key: &str| {
        strings(c, key).map(|t| t.into_iter().map(|t| t.value.text).collect::<Vec<_>>())
    };
    let spawns = texts(c, "spawns");
    let tools = strings(c, "tools")
        .filter(|t| super::rule_words::tool_names(c, "tools", t, true))
        .map(|t| t.into_iter().map(|t| t.value.text).collect::<Vec<_>>());
    let tools = tools.map(|t| match (&spawns, t.is_empty()) {
        (Some(s), true) if !s.is_empty() => SPAWN_TOOLS.iter().map(|t| (*t).to_owned()).collect(),
        _ => t,
    });
    (spawns, tools)
}

/// `run.closed-when-done` and `tasks.ended` are about the end of a turn: a
/// call is not the end of anything (#399, #989).
fn closed_on_call(c: &mut Check<'_>, stop: bool, require: Option<&[Require]>) {
    let at_end = [Require::ClosedWhenDone, Require::TasksEnded];
    let found = (require.into_iter().flatten()).find(|r| at_end.contains(r));
    if let Some(found) = found.filter(|_| !stop) {
        let why = format!(
            "{} is read at the end of a turn: a pre-tool-use rule cannot take it",
            found.name()
        );
        c.error("value.unmeetable", None, why)
            .help("put the rule on `event = \"stop\"`".into());
    }
}

/// A stop rule that requires `never` would end no turn (#247).
fn never_on_stop(c: &mut Check<'_>, stop: bool, require: Option<&[Require]>) {
    if stop && require.is_some_and(|r| r.contains(&Require::Never)) {
        let why = "a stop rule cannot require never: it would end no turn".to_owned();
        c.error("value.unmeetable", None, why).help(
            "require never on a pre-tool-use rule, which it refuses every matched call".into(),
        );
    }
}

/// The tools the built-in Claude Code binding reads as a spawn.
pub const SPAWN_TOOLS: [&str; 2] = ["Task", "Agent"];

fn event(c: &mut Check<'_>) -> Option<Event> {
    let event = c.need_text("event", "event = \"pre-tool-use\"")?;
    match event.str() {
        "pre-tool-use" => Some(Event::PreToolUse),
        "stop" => Some(Event::Stop),
        other => {
            let why = format!("unknown event {other:?}");
            let set = ["pre-tool-use", "stop"];
            c.unknown_value(event.span, why, "not an event", other, &set, '"');
            None
        }
    }
}

/// One of a closed set of words, for the event that takes it; reported
/// as not here for the other event.
fn word<T>(
    c: &mut Check<'_>,
    key: &str,
    wanted: bool,
    set: &[&str],
    parse: fn(&str) -> Option<T>,
) -> Option<Option<T>> {
    if !wanted {
        let (who, label) = match key {
            "action" => ("a stop rule", "a stop rule's only action is \"block\""),
            _ => ("a pre-tool-use rule", "repeat applies to a stop rule only"),
        };
        let why = format!("`{key}` is not used by {who}");
        return (!c.not_here(key, why, label)).then_some(None);
    }
    match c.text(key) {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(v) => match parse(v.str()) {
            Some(found) => Some(Some(found)),
            None => {
                let why = format!("unknown {key} {:?}", v.str());
                let article = if key.starts_with(['a', 'e', 'i', 'o', 'u']) {
                    "an"
                } else {
                    "a"
                };
                c.unknown_value(
                    v.span,
                    why,
                    &format!("not {article} {key}"),
                    v.str(),
                    set,
                    '"',
                );
                None
            }
        },
    }
}

/// What a rule acts on: its commands and tools, which its event decides.
fn acts_on(
    c: &mut Check<'_>,
    event: Event,
    commands: &[Vec<String>],
    (tools, kinds): (&[String], &[Kind]),
) -> bool {
    match event {
        Event::PreToolUse if commands.is_empty() && tools.is_empty() && kinds.is_empty() => {
            c.missing(
                "commands",
                "a pre-tool-use rule",
                "commands = [\"git commit\"]   (or tools = [\"Edit\"], or kinds = [\"write\"])",
            );
            false
        }
        // A stop rule's scope keys are optional (#754).
        Event::Stop | Event::PreToolUse => true,
    }
}

/// The `paths` key: globs over the edited file, for a rule that names
/// tools and no commands, with at least one pattern that is not an
/// exclusion.
fn paths(
    c: &mut Check<'_>,
    commands: &[Vec<String>],
    (tools, kinds): (&[String], &[Kind]),
) -> Option<Vec<String>> {
    let paths = strings(c, "paths")?;
    if paths.is_empty() {
        return Some(Vec::new());
    }
    if !commands.is_empty() || (tools.is_empty() && kinds.is_empty()) {
        let why = "`paths` applies to a rule that names tools or kinds and no commands".into();
        return (!c.not_here("paths", why, "this rule names commands")).then(Vec::new);
    }
    if !globs(c, &paths, "paths") {
        return None;
    }
    if paths.iter().all(|p| p.str().starts_with('!')) {
        let span = paths.first().map(|p| p.span);
        let why = "`paths` names at least one pattern without !".into();
        c.error("value.form", span, why).label("only exclusions");
        return None;
    }
    Some(paths.into_iter().map(|p| p.value.text).collect())
}

/// A stop rule's `action = "block"` and `limit` (#184): `Some(limit)` for
/// a blocking rule (default 1, at most 8), `None` for one that nudges;
/// the outer `None` when a key is wrong.
fn blocking(c: &mut Check<'_>, stop: bool) -> Option<Option<usize>> {
    if !stop {
        if c.doc.get("limit").is_none() {
            return Some(None);
        }
        let why = "`limit` is not used by a pre-tool-use rule".to_owned();
        return (!c.not_here("limit", why, "limit applies to a blocking stop rule only"))
            .then_some(None);
    }
    let action = match c.text("action") {
        Field::Absent => false,
        Field::Bad => return None,
        Field::Got(t) if t.str() == "block" => true,
        Field::Got(t) => {
            let why = format!("a stop rule's action is \"block\", not {:?}", t.str());
            c.unknown_value(t.span, why, "not a stop action", t.str(), &["block"], '"');
            return None;
        }
    };
    match (action, c.int("limit", (1, 8), 1)) {
        (true, Field::Got(n)) => usize::try_from(n.value).ok().map(Some),
        (true, Field::Absent) => Some(Some(1)),
        (false, Field::Absent) => Some(None),
        (false, Field::Got(n)) => {
            let d = c.error(
                "value.conflict",
                Some(n.span),
                "`limit` needs action = \"block\"".into(),
            );
            d.help("add a line: action = \"block\"".to_owned());
            None
        }
        (_, Field::Bad) => None,
    }
}

/// `saw_since` and `saw_by`, each of a closed set, for a rule that
/// requires `saw:`; the defaults when absent.
fn saw_keys(c: &mut Check<'_>, require: Option<&[Require]>) -> Option<(Since, By)> {
    let since = word(c, "saw_since", true, &["cut", "session"], Since::parse)?;
    let by = word(c, "saw_by", true, &["actor", "session"], By::parse)?;
    let saw = require.is_none_or(|r| r.iter().any(|q| matches!(q, Require::Saw(..))));
    if !saw {
        let mut refused = false;
        for key in ["saw_since", "saw_by"] {
            let why = format!("`{key}` is used by a rule that requires saw:");
            refused |= c.not_here(key, why, "this rule requires no saw:");
        }
        if refused {
            return None;
        }
    }
    Some((since.unwrap_or(Since::Cut), by.unwrap_or(By::Actor)))
}

/// The `agents` key: on a pre-tool-use rule the actors whose calls it
/// judges, on a stop rule the actors whose stops it judges (#720); a stop
/// rule without it judges the main agent's stop only.
fn agent_key(c: &mut Check<'_>) -> Option<Vec<String>> {
    agents(c)
}

/// A pre-tool-use rule must say its action; a stop rule asks.
fn settle_action(
    c: &mut Check<'_>,
    event: Event,
    action: Option<Option<Action>>,
) -> Option<Action> {
    match (event, action) {
        (Event::PreToolUse, Some(None)) => {
            c.missing(
                "action",
                "a pre-tool-use rule",
                "action = \"deny\"   (or \"ask\")",
            );
            None
        }
        (Event::PreToolUse, Some(Some(a))) => Some(a),
        (Event::Stop, _) => Some(Action::Ask),
        (_, None) => None,
    }
}

/// Parse and check one rule file whose name is `<stem>.toml`.
pub fn check(text: &str, stem: &str, path: &str) -> Result<Rule, Report> {
    let mut c = Check::read(path, text, "a guard rule");
    let written = c.doc.get("event").map(|e| format!("{:?}", e.value));
    let candidates: &[&str] = match written {
        Some(w) if w.contains("\"stop\"") => &STOP,
        Some(w) if w.contains("\"pre-tool-use\"") => &PRE,
        _ => &KEYS,
    };
    c.unknown_keys(&KEYS, candidates, "not a guard rule key");
    schema(&mut c, SCHEMA);
    let id = c.need_text("id", &format!("id = \"{stem}\""));
    let id = id.filter(|id| c.named("id", id, stem));
    let event = event(&mut c);
    let commands = commands(&mut c);
    let (spawns, tools) = spawns_and_tools(&mut c);
    let kinds = kinds(&mut c, commands.as_deref());
    let (pre, stop) = (event == Some(Event::PreToolUse), event == Some(Event::Stop));
    let words = super::rule_words::keys(&mut c, commands.as_deref());
    let action = match stop {
        true => Some(None),
        false => word(&mut c, "action", true, &["deny", "ask"], Action::parse),
    };
    let block = blocking(&mut c, stop);
    let repeat = word(&mut c, "repeat", !pre, &["session", "turn"], Repeat::parse);
    let mode = word(&mut c, "mode", true, &["enforce", "audit"], Mode::parse);
    let audit_until = super::audit_end::read(&mut c, mode);
    let repos = repos(&mut c);
    let require = requirements(&mut c);
    never_on_stop(&mut c, stop, require.as_deref());
    closed_on_call(&mut c, stop, require.as_deref());
    let agents = agent_key(&mut c);
    let saw = saw_keys(&mut c, require.as_deref());
    let description = description(&mut c);
    let (Some(event), Some(commands), Some(tools), Some(kinds)) = (event, commands, tools, kinds)
    else {
        return c.finish(None);
    };
    let acts = acts_on(&mut c, event, &commands, (&tools, &kinds));
    let paths = paths(&mut c, &commands, (&tools, &kinds));
    let action = settle_action(&mut c, event, action);
    let rule = (|| {
        acts.then_some(())?;
        Some(Rule {
            id: id?.value.text,
            path: path.to_owned(),
            event,
            commands,
            words: words?,
            tools,
            kinds,
            paths: paths?,
            repos: repos?,
            agents: agents?,
            spawns: spawns?,
            saw_since: saw?.0,
            saw_by: saw?.1,
            require: require?,
            action: action?,
            repeat: repeat?.unwrap_or(Repeat::Session),
            block: block?,
            mode: mode?.unwrap_or(Mode::Enforce),
            audit_until: audit_until?,
            lapsed: None,
            description: description?.unwrap_or_default(),
        })
    })();
    c.finish(rule)
}
