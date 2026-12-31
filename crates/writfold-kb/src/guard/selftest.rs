//! `writfold kb guard selftest [--hooks FILE] [--json]` (#717): proves,
//! before a session, that this host's guards would run. It reads the
//! host's hook registrations, runs each registered command line as it is
//! written with a probe event (`"writfold_probe": true`, answered by
//! [`crate::hook::probe`] and nothing else) and expects the probe's line
//! within the registration's timeout. It reports a command that does not
//! answer, a site Core has and the file does not register, a rule whose
//! scope names a call the PreToolUse matcher does not show, and a
//! required rule that does not load. It cannot see a host that does not
//! read the file it was given. Exit 0 when whole, 2 on any finding.
mod run;

use crate::hook::EVENTS;
use crate::workspace::discover;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use writfold_core::rulescope::kind::Kind;

/// Host driver class reported by `writfold kb guard selftest` (#1749).
///
/// Core under external hooks (`HookMonitor`) decides each event *as reported*;
/// the host's tools are opaque to Core, so tool-effect laws (`sound`,
/// `nothing_beyond`, compare-and-swap, the frame) hold only for a driver that
/// links `writfold-core`'s kernels and owns the performers (`KernelLinked`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverClass {
    HookMonitor,
    KernelLinked,
}

impl DriverClass {
    pub const fn name(self) -> &'static str {
        match self {
            Self::HookMonitor => "hook-monitor",
            Self::KernelLinked => "kernel-linked",
        }
    }

    pub const fn summary(self) -> &'static str {
        match self {
            Self::HookMonitor => {
                "decides reported events; tool IO is opaque to Core (not a kernel-linked driver)"
            }
            Self::KernelLinked => "links Core's kernels and owns each performer's frame",
        }
    }
}

/// What was asked.
#[derive(Clone, Debug, Default)]
pub struct Args {
    pub hooks: Option<PathBuf>,
    pub kb: Option<PathBuf>,
    pub cwd: PathBuf,
    pub json: bool,
}

/// What to print and the exit code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selftest {
    pub stdout: String,
    pub stderr: String,
    pub exit: u8,
}

/// One line of the report: `site session-start ok …`.
struct Line {
    what: &'static str,
    name: String,
    status: &'static str,
    detail: String,
}

impl Line {
    fn finding(&self) -> bool {
        self.status != "ok"
    }
}

fn usage(why: &str) -> Selftest {
    Selftest {
        stdout: String::new(),
        stderr: format!("writfold kb guard selftest: {why}\n"),
        exit: 1,
    }
}

/// The registrations file: `--hooks`, else the plugin's own under
/// `CLAUDE_PLUGIN_ROOT`, else the one in the repository above the working
/// directory.
fn hooks_file(args: &Args) -> Result<PathBuf, String> {
    if let Some(file) = &args.hooks {
        return Ok(file.clone());
    }
    let from_root = std::env::var_os("CLAUDE_PLUGIN_ROOT")
        .filter(|v| !v.is_empty())
        .map(|root| PathBuf::from(root).join("hooks/hooks.json"));
    let near = args
        .cwd
        .ancestors()
        .map(|dir| dir.join("plugins/writfold/hooks/hooks.json"));
    from_root
        .into_iter()
        .chain(near)
        .find(|file| file.is_file())
        .ok_or_else(|| {
            "no hooks file found: pass --hooks FILE (the plugin's hooks/hooks.json)".into()
        })
}

/// `session-start` → `SessionStart`.
fn camel(event: &str) -> String {
    event
        .split('-')
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_ascii_uppercase().to_string() + chars.as_str()
            })
        })
        .collect()
}

/// The tool names a rule's scope names, as sample names the matcher is
/// asked about: a tool, a `prefix*` pattern as `prefix` and `x`, a shell
/// command as `Bash`, and a kind by the tool Claude Code names it with.
fn shown_to(rule: &crate::guard::rules::Rule) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for tool in &rule.tools {
        let sample = tool
            .strip_suffix('*')
            .map_or_else(|| tool.clone(), |p| format!("{p}x"));
        out.push((format!("tool {tool}"), sample));
    }
    let host = super::binding::Binding::claude_code();
    let mut want: Vec<(&str, Option<super::event::Kind>)> = Vec::new();
    if !rule.commands.is_empty() {
        want.push(("a shell command", Some(super::event::Kind::Shell)));
    }
    for kind in &rule.kinds {
        want.push(match kind {
            Kind::Read => ("kind read", Some(super::event::Kind::FileRead)),
            Kind::Write => ("kind write", Some(super::event::Kind::FileWrite)),
            Kind::Shell => ("kind shell", Some(super::event::Kind::Shell)),
            Kind::Skill => ("kind skill", Some(super::event::Kind::Skill)),
            Kind::Spawn => ("kind spawn", Some(super::event::Kind::Spawn)),
            Kind::Tool => continue,
        });
    }
    for (what, kind) in want {
        if let Some(tool) = kind.and_then(|k| host.tool_of(k)) {
            out.push((what.to_owned(), tool.to_owned()));
        }
    }
    out
}

/// The rule findings: rules the matcher does not show and required rules
/// that did not load.
fn rules(args: &Args, matcher: Option<&str>) -> Vec<Line> {
    let rule_line = |name: &str, status: &'static str, detail: String| Line {
        what: "rule",
        name: name.to_owned(),
        status,
        detail,
    };
    let Ok(ws) = discover(args.kb.as_deref(), &args.cwd) else {
        return vec![rule_line(
            "-",
            "UNREAD",
            "no KB here; rules were not checked".into(),
        )];
    };
    let loaded = crate::guard::matched::Loaded::find(
        &ws.root,
        std::slice::from_ref(&args.cwd),
        crate::time::now(),
    );
    let mut out = Vec::new();
    let shown = match matcher.map(regex::Regex::new) {
        None => None,
        Some(Ok(re)) => Some(re),
        Some(Err(why)) => {
            out.push(rule_line(
                "-",
                "BADMATCHER",
                format!("the PreToolUse matcher is not a pattern: {why}"),
            ));
            None
        }
    };
    for rule in loaded.iter().flat_map(|l| l.all()) {
        if rule.event != crate::guard::rules::Event::PreToolUse {
            continue;
        }
        for (what, sample) in shown_to(rule) {
            if shown.as_ref().is_some_and(|re| !re.is_match(&sample)) {
                out.push(rule_line(
                    &rule.id,
                    "UNSEEN",
                    format!("scopes {what}; the PreToolUse matcher does not show {sample}"),
                ));
            }
        }
    }
    if let Ok(Some(site)) = crate::guard::posture::read(&ws.root) {
        for id in &site.required {
            if !loaded.as_ref().is_some_and(|l| l.has(id)) {
                out.push(rule_line(
                    id,
                    "MISSING",
                    "a required rule that did not load".into(),
                ));
            }
        }
    }
    out
}

/// `writfold 0.6.0 posture=open rules=7 problems=0` from the probe line.
fn answered_with(line: &str) -> String {
    let version = line
        .split_whitespace()
        .find_map(|w| w.strip_prefix("version="));
    let rest = line
        .split_whitespace()
        .filter(|w| {
            !w.starts_with("site=")
                && !w.starts_with("version=")
                && *w != crate::hook::probe::ANSWER
        })
        .collect::<Vec<_>>()
        .join(" ");
    format!("writfold {} {rest}", version.unwrap_or("?"))
}

/// The sites: each of Core's, with what its registration answered.
fn sites(config: &Value, args: &Args, file: &Path) -> (Vec<Line>, Option<String>, Option<String>) {
    let mut out = Vec::new();
    let (mut matcher, mut posture) = (None, None);
    for event in EVENTS {
        let named = camel(event);
        let groups = config["hooks"][named.as_str()]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let commands: Vec<(Option<String>, Value)> = groups
            .iter()
            .flat_map(|g| {
                let m = g["matcher"].as_str().map(str::to_owned);
                g["hooks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(move |h| (m.clone(), h.clone()))
            })
            .collect();
        if commands.is_empty() {
            out.push(Line {
                what: "site",
                name: event.to_owned(),
                status: "MISSING",
                detail: format!("not registered in {}", file.display()),
            });
        }
        for (m, hook) in commands {
            let answered = run::probe(event, &named, &hook, args);
            if event == "pre-tool-use" {
                matcher = matcher.or(m);
            }
            let (status, detail) = match answered {
                Ok(line) => {
                    if event == "pre-tool-use" {
                        posture = line
                            .split_whitespace()
                            .find_map(|w| w.strip_prefix("posture="))
                            .map(str::to_owned);
                    }
                    ("ok", answered_with(&line))
                }
                Err(why) => ("FAILS", why),
            };
            out.push(Line {
                what: "site",
                name: event.to_owned(),
                status,
                detail,
            });
        }
    }
    (out, matcher, posture)
}

fn render(
    driver: DriverClass,
    lines: &[Line],
    file: &Path,
    posture: Option<&str>,
    json: bool,
) -> String {
    let bad = lines.iter().filter(|l| l.finding()).count();
    let next =
        "fix the registration or reinstall the plugin, then run writfold kb guard selftest again";
    if json {
        let rows: Vec<Value> = lines
            .iter()
            .map(
                |l| json!({"what": l.what, "name": l.name, "status": l.status, "detail": l.detail}),
            )
            .collect();
        let value = json!({"writfold_selftest": 1,
            "driver": {"class": driver.name(), "summary": driver.summary()},
            "hooks": file.display().to_string(),
            "posture": posture, "findings": bad, "lines": rows,
            "next": (bad > 0).then_some(next)});
        return format!("{value}\n");
    }
    let mut text = String::new();
    for l in lines {
        text.push_str(&format!(
            "{} {:<20} {:<8} {}\n",
            l.what, l.name, l.status, l.detail
        ));
    }
    if bad > 0 {
        text.push_str(&format!("next: {next}\n"));
    }
    text
}

/// Run the self-test.
pub fn run(args: &Args) -> Selftest {
    let file = match hooks_file(args) {
        Ok(file) => file,
        Err(why) => return usage(&why),
    };
    let config: Value = match crate::files::text(&file) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(why) => return usage(&format!("{} is not JSON: {why}", file.display())),
        },
        Err(why) => return usage(&format!("cannot read {}: {why}", file.display())),
    };
    let driver = DriverClass::HookMonitor;
    let mut lines = vec![Line {
        what: "driver",
        name: driver.name().to_owned(),
        status: "ok",
        detail: driver.summary().to_owned(),
    }];
    let (site_lines, matcher, posture) = sites(&config, args, &file);
    lines.extend(site_lines);
    lines.extend(rules(args, matcher.as_deref()));
    let exit = if lines.iter().any(Line::finding) {
        2
    } else {
        0
    };
    Selftest {
        stdout: render(driver, &lines, &file, posture.as_deref(), args.json),
        stderr: String::new(),
        exit,
    }
}
