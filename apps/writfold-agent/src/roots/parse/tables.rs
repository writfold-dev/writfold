//! Non-statement table readers for `harness.toml`, all using
//! `writfold_sources::defs::Check` and `Field` (#1677).
use super::super::{At, Declared, GoalConfig, ModelSetting, TasksDeclared, Tracker};
use super::raw_value;
use writfold_sources::defs::{Check, Field, Value};

/// Report every key in the current table not in `allowed`.
pub(super) fn reject_unknown(c: &mut Check<'_>, allowed: &[&str], table: &str) {
    let keys: Vec<(String, writfold_sources::diag::Span)> = c
        .doc
        .entries
        .iter()
        .map(|e| (e.key.value.clone(), e.key.span))
        .collect();
    for (k, span) in keys {
        if !allowed.contains(&k.as_str()) {
            c.error(
                "key.unknown",
                Some(span),
                format!("`{k}` is not a key of `[{table}]`"),
            );
        }
    }
}

fn strings(c: &mut Check<'_>, key: &str) -> Option<(Vec<String>, usize)> {
    let Field::Got(list) = c.list(key) else {
        return None;
    };
    let line = usize::try_from(c.sink.at(list.span).line).unwrap_or(1);
    let mut out = Vec::new();
    for item in list.value {
        let word = item.str();
        if word.is_empty() || word.contains('\0') {
            c.error(
                "key.value",
                Some(item.span),
                "list items must be non-empty strings".into(),
            );
        } else {
            out.push(word.to_owned());
        }
    }
    Some((out, line))
}

pub(super) fn read_run(check: &mut Check<'_>, declared: &mut Declared, at: usize, _line: usize) {
    check.within(at, "`[run]`", |c| {
        if let Some(span) = c.key_span("pass") {
            c.error(
                "key.removed",
                Some(span),
                "`[run] pass` was replaced by `[hold]` with `scopes = [\"network:...\"]`".into(),
            );
        }
        reject_unknown(c, &["tools", "env", "signin", "pass"], "run");
        if let Some((tools, _)) = strings(c, "tools") {
            declared.tools = tools;
        }
        if let Some((env, _)) = strings(c, "env") {
            declared.env = env;
        }
        if let Some((signin, line)) = strings(c, "signin") {
            declared.signin = Some((signin, line));
        }
    });
}

pub(super) fn read_mcp(
    check: &mut Check<'_>,
    declared: &mut Declared,
    at: usize,
    name: &str,
    line: usize,
) {
    let mut server = crate::mcp::Server::named(name, line);
    check.within(at, "`[mcp]`", |c| {
        reject_unknown(c, &["command", "env"], "mcp");
        if let Some((cmd, _)) = strings(c, "command") {
            server.set("command", cmd);
        }
        if let Some((env, _)) = strings(c, "env") {
            server.set("env", env);
        }
    });
    declared.mcp.push(server);
}

pub(super) fn read_mode(check: &mut Check<'_>, declared: &mut Declared, at: usize) {
    check.within(at, "`[mode]`", |c| {
        reject_unknown(c, &["start", "most", "open_in_cycle"], "mode");
        for (key, slot) in [
            ("start", &mut declared.mode.start),
            ("most", &mut declared.mode.most),
        ] {
            if let Field::Got(v) = c.text(key) {
                let line = usize::try_from(c.sink.at(v.span).line).unwrap_or(1);
                match crate::roots::modes::named(v.str()) {
                    Some(m) => *slot = Some((m, line)),
                    None => {
                        c.error(
                            "key.value",
                            Some(v.span),
                            "a mode is \"confirm\", \"auto\", \"flow\" or \"open\"".into(),
                        );
                    }
                }
            }
        }
        if let Field::Got(b) = c.flag("open_in_cycle") {
            let line = usize::try_from(c.sink.at(b.span).line).unwrap_or(1);
            declared.mode.open_in_cycle = Some((b.value, line));
        }
    });
}

pub(super) fn read_mode_under(
    check: &mut Check<'_>,
    declared: &mut Declared,
    at: usize,
    line: usize,
) {
    let mut under = crate::roots::modes::Under {
        path: None,
        most: None,
        line,
    };
    check.within(at, "`[[mode.under]]`", |c| {
        reject_unknown(c, &["path", "most"], "mode.under");
        if let Field::Got(p) = c.text("path") {
            if p.str().is_empty() {
                c.error(
                    "key.value",
                    Some(p.span),
                    "`path` is a quoted folder".into(),
                );
            } else {
                under.path = Some(p.str().to_owned());
            }
        }
        if let Field::Got(v) = c.text("most") {
            match crate::roots::modes::named(v.str()) {
                Some(m) => under.most = Some(m),
                None => {
                    c.error(
                        "key.value",
                        Some(v.span),
                        "a mode is \"confirm\", \"auto\", \"flow\" or \"open\"".into(),
                    );
                }
            }
        }
    });
    declared.mode.under.push(under);
}

fn read_model_word(c: &mut Check<'_>, key: &str, line: usize) -> Option<(Option<String>, usize)> {
    let Field::Got(v) = c.text(key) else {
        return None;
    };
    let kline = usize::try_from(c.sink.at(v.span).line).unwrap_or(line);
    if v.str().is_empty() || v.str().contains(char::is_whitespace) {
        c.error(
            "key.value",
            Some(v.span),
            format!("`{key}` is one word: {key} = \"…\""),
        );
        return Some((None, kline));
    }
    Some((Some(v.str().to_owned()), kline))
}

pub(super) fn read_model(check: &mut Check<'_>, declared: &mut Declared, at: usize, line: usize) {
    check.within(at, "`[model]`", |c| {
        if let Some(span) = c.key_span("children") {
            c.error(
                "key.removed",
                Some(span),
                "`[model] children` was replaced by `[hold]` (operator) or `[only]` (project) with `scopes = [\"model:...\"]`"
                    .into(),
            );
        }
        reject_unknown(c, &["id", "effort", "ids", "strict", "children"], "model");
        if let Field::Got(b) = c.flag("strict") {
            let sline = usize::try_from(c.sink.at(b.span).line).unwrap_or(line);
            declared.strict = Some((b.value, sline));
        }
        let mut set = ModelSetting::default();
        let mut first = None;
        for (key, target) in [("id", &mut set.id), ("effort", &mut set.effort)] {
            if let Some((val, kline)) = read_model_word(c, key, line) {
                first.get_or_insert(kline);
                if let Some(w) = val {
                    *target = Some(w);
                }
            }
        }
        if let Some((ids, kline)) = strings(c, "ids") {
            first.get_or_insert(kline);
            set.ids = ids;
        }
        if let Some(first_line) = first {
            declared.model = Some((set, first_line));
        }
    });
}

pub(super) fn read_compact(check: &mut Check<'_>, declared: &mut Declared, at: usize, line: usize) {
    check.within(at, "`[compact]`", |c| {
        reject_unknown(c, &["at"], "compact");
        let Some((val, span)) = raw_value(c, "at") else {
            return;
        };
        let aline = usize::try_from(c.sink.at(span).line).unwrap_or(line);
        let parsed = match val {
            Value::Int(n) => u64::try_from(*n).map(At::Tokens).map_err(|_| {
                "`at` is a share of the window (\"70%\") or a number of tokens".into()
            }),
            Value::Str(t) => At::read(&t.text),
            _ => Err("`at` is a share of the window (\"70%\") or a number of tokens".into()),
        };
        match parsed {
            Ok(at_val) => declared.compact = Some((at_val, aline)),
            Err(why) => {
                c.error("key.value", Some(span), why);
            }
        }
    });
}

pub(super) fn read_usage(check: &mut Check<'_>, declared: &mut Declared, at: usize) {
    check.within(at, "`[usage]`", |c| {
        reject_unknown(c, &["record", "ask"], "usage");
        if let Field::Got(b) = c.flag("record") {
            let line = usize::try_from(c.sink.at(b.span).line).unwrap_or(1);
            declared.record = Some((b.value, line));
        }
        if let Field::Got(b) = c.flag("ask") {
            let line = usize::try_from(c.sink.at(b.span).line).unwrap_or(1);
            declared.ask = Some((b.value, line));
        }
    });
}

pub(super) fn read_instructions(check: &mut Check<'_>, declared: &mut Declared, at: usize) {
    check.within(at, "`[instructions]`", |c| {
        reject_unknown(c, &["load"], "instructions");
        if let Field::Got(b) = c.flag("load") {
            let line = usize::try_from(c.sink.at(b.span).line).unwrap_or(1);
            declared.instructions = Some((b.value, line));
        }
    });
}

pub(super) fn read_reports(check: &mut Check<'_>, declared: &mut Declared, at: usize, line: usize) {
    check.within(at, "`[reports]`", |c| {
        reject_unknown(c, &["deny", "to"], "reports");
        let mut tracker = Tracker::default();
        if let Field::Got(v) = c.text("deny")
            && let Err(why) = tracker.set_word("deny", v.str())
        {
            c.error("key.value", Some(v.span), why);
        }
        if let Field::Got(v) = c.text("to")
            && let Err(why) = tracker.set_word("to", v.str())
        {
            c.error("key.value", Some(v.span), why);
        }
        declared.reports = Some((tracker, line));
    });
}

pub(super) fn read_turn(check: &mut Check<'_>, declared: &mut Declared, at: usize) {
    check.within(at, "`[turn]`", |c| {
        reject_unknown(c, &["requests"], "turn");
        if let Field::Got(n) = c.int("requests", (20, i64::MAX), 100) {
            let line = usize::try_from(c.sink.at(n.span).line).unwrap_or(1);
            let count = u64::try_from(n.value).unwrap_or(20);
            declared.turn = Some((count, line));
        }
    });
}

pub(super) fn read_goal(check: &mut Check<'_>, declared: &mut Declared, at: usize, line: usize) {
    check.within(at, "`[goal]`", |c| {
        reject_unknown(c, &["requests", "stops"], "goal");
        let mut cfg = GoalConfig::default();
        let mut first_line = line;
        let mut any = false;
        if let Field::Got(n) = c.int("requests", (1, i64::MAX), 300) {
            first_line = usize::try_from(c.sink.at(n.span).line).unwrap_or(line);
            any = true;
            cfg.requests = u64::try_from(n.value).unwrap_or(GoalConfig::default().requests);
        }
        if let Field::Got(n) = c.int(
            "stops",
            (1, i64::from(super::super::goal_cfg::MAX_STOPS as u32)),
            8,
        ) {
            if !any {
                first_line = usize::try_from(c.sink.at(n.span).line).unwrap_or(line);
            }
            any = true;
            cfg.stops = u64::try_from(n.value).unwrap_or(GoalConfig::default().stops);
        }
        if any {
            declared.goal = Some((cfg, first_line));
        }
    });
}

pub(super) fn read_tasks(check: &mut Check<'_>, declared: &mut Declared, at: usize) {
    check.within(at, "`[tasks]`", |c| {
        reject_unknown(
            c,
            &["on", "wake", "session", "agent", "hours", "wakes"],
            "tasks",
        );
        let mut t = TasksDeclared::default();
        if let Field::Got(b) = c.flag("on") {
            let line = usize::try_from(c.sink.at(b.span).line).unwrap_or(1);
            t.on = Some((b.value, line));
        }
        if let Field::Got(b) = c.flag("wake") {
            t.wake = Some(b.value);
        }
        if let Field::Got(n) = c.int("session", (1, i64::MAX), 4) {
            t.session = usize::try_from(n.value).ok();
        }
        if let Field::Got(n) = c.int("agent", (1, i64::MAX), 2) {
            t.agent = usize::try_from(n.value).ok();
        }
        if let Field::Got(n) = c.int("hours", (1, i64::MAX), 8) {
            t.hours = u64::try_from(n.value).ok();
        }
        if let Field::Got(n) = c.int(
            "wakes",
            (0, i64::from(super::super::tasks_cfg::MAX_WAKES)),
            3,
        ) {
            t.wakes = u32::try_from(n.value).ok();
        }
        if t != TasksDeclared::default() {
            declared.tasks = Some(t);
        }
    });
}

pub(super) fn read_start(check: &mut Check<'_>, declared: &mut Declared, at: usize) {
    check.within(at, "`[start]`", |c| {
        reject_unknown(c, &["remember"], "start");
        if let Field::Got(b) = c.flag("remember") {
            let line = usize::try_from(c.sink.at(b.span).line).unwrap_or(1);
            declared.remember = Some((b.value, line));
        }
    });
}

pub(super) fn read_update(check: &mut Check<'_>, declared: &mut Declared, at: usize) {
    use writfold_core::native::update::Mode;
    check.within(at, "`[update]`", |c| {
        reject_unknown(c, &["mode"], "update");
        if let Field::Got(v) = c.text("mode") {
            let line = usize::try_from(c.sink.at(v.span).line).unwrap_or(1);
            match v.str() {
                "auto" => declared.update = Some((Mode::Auto, line)),
                "notify" => declared.update = Some((Mode::Notify, line)),
                "off" => declared.update = Some((Mode::Off, line)),
                _ => {
                    c.error(
                        "key.value",
                        Some(v.span),
                        "`mode` is \"auto\", \"notify\" or \"off\"".into(),
                    );
                }
            }
        }
    });
}
