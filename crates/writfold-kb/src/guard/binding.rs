//! Harness bindings (#183): how one harness's own event becomes
//! [`SiteEvent`]. Claude Code's is built in; another harness's is a file
//! in the KB, `.writfold/harness/<id>.toml` (`writfold-harness/1`),
//! checked like every definition, each fault at its line and column.
//!
//! ```toml
//! schema = "writfold-harness/1"
//! id = "example"
//! session = "sessionId"
//! shell = ["bash: command", "terminal: commandLine"]   # tool name: input field
//! file_write = ["edit: path"]
//! reports = ["shell", "file.write"]
//! file_read_lines = ["view: file.startLine file.numLines file.totalLines"]
//! ```
//!
//! The event's tool name, tool input and working directory are read at
//! `tool`, `input` and `cwd` (defaults `tool_name`, `tool_input`, `cwd`).
//! A tool no list names is of kind `tool`. `file_read_lines` names, for a
//! read tool, the three fields of the call's result (at `output`, default
//! `tool_response`) that hold the first line returned, the number of lines
//! returned and the number of lines in the file (#371); a binding without
//! it reports no extent.
use super::event::{KINDS, Kind, SiteEvent};
use crate::defs::toml::Spanned;
use crate::defs::{Check, Field};
use crate::gate::def_check::schema;
use serde_json::{Map, Value};
use std::path::Path;
use writfold_core::diag::Report;
use writfold_core::extent::Lines;

pub const SCHEMA: &str = "writfold-harness/1";
pub const DIR: &str = ".writfold/harness";
/// Where a call's result is, unless a binding says otherwise.
const OUTPUT: &str = "tool_response";
const KEYS: [&str; 17] = [
    "schema",
    "id",
    "session",
    "actor",
    "actor_type",
    "tool",
    "input",
    "cwd",
    "shell",
    "file_write",
    "file_read",
    "skill",
    "spawn",
    "reports",
    "output",
    "file_read_lines",
    "shell_marker",
];
const LISTS: [(&str, Kind); 5] = [
    ("shell", Kind::Shell),
    ("file_write", Kind::FileWrite),
    ("file_read", Kind::FileRead),
    ("skill", Kind::Skill),
    ("spawn", Kind::Spawn),
];

/// One harness's binding.
#[derive(Clone, Debug)]
pub struct Binding {
    pub id: String,
    session: String,
    actor: Option<String>,
    actor_type: Option<String>,
    tool: String,
    input: String,
    cwd: String,
    /// Each named tool, its kind and the input field its subject is in.
    tools: Vec<(String, Kind, String)>,
    /// The kinds this harness shows a hook.
    pub reports: Vec<Kind>,
    /// Where the result of a call is.
    output: String,
    /// Each read tool whose result reports its extent, with the field
    /// paths of the first line, the lines returned and the file's lines.
    lines: Vec<(String, [String; 3])>,
    /// The environment variable the host sets in the shells it spawns for
    /// its shell tool (#745); `None`: none can be relied on.
    pub shell_marker: Option<String>,
}

fn named(list: &[(&str, Kind, &str)]) -> Vec<(String, Kind, String)> {
    list.iter()
        .map(|(t, k, f)| ((*t).to_owned(), *k, (*f).to_owned()))
        .collect()
}

impl Binding {
    /// A tool this binding maps to `kind`, if any.
    pub fn tool_of(&self, kind: Kind) -> Option<&str> {
        (self.tools.iter())
            .find(|(_, k, _)| *k == kind)
            .map(|(tool, _, _)| tool.as_str())
    }

    /// Claude Code's own event.
    pub fn claude_code() -> Self {
        Binding {
            id: "claude-code".into(),
            session: "session_id".into(),
            actor: Some("agent_id".into()),
            actor_type: Some("agent_type".into()),
            tool: "tool_name".into(),
            input: "tool_input".into(),
            cwd: "cwd".into(),
            tools: named(&[
                ("Bash", Kind::Shell, "command"),
                ("Write", Kind::FileWrite, "file_path"),
                ("Edit", Kind::FileWrite, "file_path"),
                ("MultiEdit", Kind::FileWrite, "file_path"),
                ("NotebookEdit", Kind::FileWrite, "notebook_path"),
                ("Read", Kind::FileRead, "file_path"),
                ("Skill", Kind::Skill, "skill"),
                ("Task", Kind::Spawn, "subagent_type"),
                ("Agent", Kind::Spawn, "subagent_type"),
            ]),
            reports: vec![
                Kind::Shell,
                Kind::FileWrite,
                Kind::FileRead,
                Kind::Skill,
                Kind::Spawn,
                Kind::Tool,
            ],
            output: OUTPUT.into(),
            // Seen in the `tool_response` of Claude Code's Read (#371).
            lines: vec![(
                "Read".into(),
                [
                    "file.startLine".into(),
                    "file.numLines".into(),
                    "file.totalLines".into(),
                ],
            )],
            shell_marker: Some("CLAUDECODE".into()),
        }
    }

    /// The Writfold harness's own binding (#476): it reports every kind,
    /// and a read reports the lines it returned, so a rule written with
    /// `kinds` and `saw:file.read.whole:` is judged the same under it as
    /// under any host that tells. Its event is `session_id`, `agent_id`,
    /// `tool_name` (`read`, `edit`, `run`, `kb`, `skill`, `spawn`; any
    /// other is a `tool`), `tool_input.subject` and, for a read,
    /// `tool_response.lines.{first,returned,total}`.
    pub fn native() -> Self {
        Binding {
            id: "native".into(),
            session: "session_id".into(),
            actor: Some("agent_id".into()),
            actor_type: Some("agent_type".into()),
            tool: "tool_name".into(),
            input: "tool_input".into(),
            cwd: "cwd".into(),
            tools: named(&[
                ("read", Kind::FileRead, "subject"),
                ("edit", Kind::FileWrite, "subject"),
                ("run", Kind::Shell, "subject"),
                ("kb", Kind::Shell, "subject"),
                ("skill", Kind::Skill, "subject"),
                ("spawn", Kind::Spawn, "subject"),
            ]),
            reports: vec![
                Kind::Shell,
                Kind::FileWrite,
                Kind::FileRead,
                Kind::Skill,
                Kind::Spawn,
                Kind::Tool,
            ],
            output: OUTPUT.into(),
            lines: vec![(
                "read".into(),
                [
                    "lines.first".into(),
                    "lines.returned".into(),
                    "lines.total".into(),
                ],
            )],
            shell_marker: None,
        }
    }

    /// Whether this harness reports how much of a file a read returned.
    pub fn reports_extent(&self) -> bool {
        !self.lines.is_empty()
    }

    /// The binding named `id`: the built-in one, or the KB's file.
    pub fn named(kb: &Path, id: &str) -> Result<Self, String> {
        match id {
            "claude-code" => return Ok(Binding::claude_code()),
            "native" => return Ok(Binding::native()),
            _ => {}
        }
        if !crate::write::is_slug(id) {
            return Err(format!("{id:?} is not a harness id"));
        }
        let path = format!("{DIR}/{id}.toml");
        let text = std::fs::read_to_string(kb.join(&path))
            .map_err(|e| format!("cannot read the binding {path}: {e}"))?;
        check(&text, id, &path).map_err(|r| crate::defs::why(&r))
    }

    /// One event of this harness, as `via`.
    pub fn read(&self, event: &Map<String, Value>, via: &str) -> SiteEvent {
        let text = |key: &str| event.get(key).and_then(Value::as_str).map(str::to_owned);
        let tool = text(&self.tool).unwrap_or_default();
        let input = event
            .get(&self.input)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let found = self.tools.iter().find(|(t, _, _)| *t == tool);
        let kind = found.map(|(_, k, _)| *k).unwrap_or(Kind::Tool);
        let mut out = SiteEvent::new(kind, via);
        out.subject =
            found.and_then(|(_, _, f)| input.get(f).and_then(Value::as_str).map(str::to_owned));
        out.tool = tool;
        out.input = input;
        out.cwd = text(&self.cwd);
        out.session = text(&self.session);
        if let Some(actor) = self.actor.as_deref().and_then(text) {
            out.actor = actor;
        }
        out.actor_type = self.actor_type.as_deref().and_then(text);
        out.reports = Some(self.reports.clone());
        out.read_lines = self.reports_extent();
        if kind == Kind::FileRead {
            out.lines = self.extent(&out.tool, event);
        }
        out
    }

    /// The line counts a read's result reports, when all three are whole
    /// numbers at the binding's fields.
    fn extent(&self, tool: &str, event: &Map<String, Value>) -> Option<Lines> {
        let (_, [first, returned, total]) = self.lines.iter().find(|(t, _)| t == tool)?;
        let result = event.get(&self.output)?;
        let at = |path: &str| {
            path.split('.')
                .try_fold(result, |v, key| v.get(key))?
                .as_u64()
        };
        Some(Lines {
            first: at(first)?,
            returned: at(returned)?,
            total: at(total)?,
        })
    }
}

/// What to do about a rule that requires `saw:file.read.whole:` under a
/// binding that reports no extent.
pub const UNMEETABLE_HELP: &str = "map file_read_lines in the binding, record reads with guard record --lines, or soak the rule with mode = \"audit\"";

/// Why such a rule cannot be met under the bindings named.
pub fn unmeetable(rule: &str, bindings: &[String]) -> String {
    format!(
        "rule {rule} requires saw:file.read.whole:, but under the binding {} no read reports how much it returned, so this rule takes its action on every call it matches there",
        bindings.join(", ")
    )
}

/// The KB's own bindings (`.writfold/harness/*.toml`) that load and report
/// no extent, by id.
pub fn silent(kb: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(kb.join(DIR)) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".toml")?.to_owned();
            let text = std::fs::read_to_string(e.path()).ok()?;
            check(&text, &stem, &format!("{DIR}/{name}")).ok()
        })
        .filter(|b| !b.reports_extent())
        .map(|b| b.id)
        .collect();
    out.sort();
    out
}

/// `file_read_lines`: each entry `tool: first returned total`, for a tool
/// bound under `file_read`.
fn extents(
    c: &mut Check<'_>,
    tools: &[(String, Kind, String)],
) -> Option<Vec<(String, [String; 3])>> {
    let empty = Spanned {
        value: Vec::new(),
        span: Default::default(),
    };
    let items = c.list("file_read_lines").or(empty)?;
    let mut out = Vec::new();
    let mut ok = true;
    for item in items.value {
        let parsed = item.str().split_once(':').and_then(|(t, f)| {
            let fields: Vec<String> = f.split_whitespace().map(str::to_owned).collect();
            let fields: [String; 3] = fields.try_into().ok()?;
            Some((t.trim().to_owned(), fields))
        });
        match parsed {
            Some((tool, fields)) if !tool.is_empty() => {
                if !tools
                    .iter()
                    .any(|(t, k, _)| *t == tool && *k == Kind::FileRead)
                {
                    let why = format!("tool {tool:?} is not bound under file_read");
                    c.error("value.unknown", Some(item.span), why)
                        .label("not a read tool");
                    ok = false;
                } else if out.iter().any(|(t, _): &(String, [String; 3])| *t == tool) {
                    let why = format!("tool {tool:?} is given line counts twice");
                    c.error("value.twice", Some(item.span), why)
                        .label("given again");
                    ok = false;
                } else {
                    out.push((tool, fields));
                }
            }
            _ => {
                let why = format!("{:?} is not `tool: first returned total`", item.str());
                c.error("value.form", Some(item.span), why).help(
                    "write it as file_read_lines = [\"view: file.startLine file.numLines file.totalLines\"]"
                        .into(),
                );
                ok = false;
            }
        }
    }
    ok.then_some(out)
}

fn pairs(c: &mut Check<'_>, key: &str, kind: Kind, out: &mut Vec<(String, Kind, String)>) -> bool {
    let empty = Spanned {
        value: Vec::new(),
        span: Default::default(),
    };
    let Some(items) = c.list(key).or(empty) else {
        return false;
    };
    let mut ok = true;
    for item in items.value {
        match item
            .str()
            .split_once(':')
            .map(|(t, f)| (t.trim(), f.trim()))
        {
            Some((tool, field)) if !tool.is_empty() && !field.is_empty() => {
                if out.iter().any(|(t, _, _)| t == tool) {
                    let why = format!("tool {tool:?} is bound twice");
                    c.error("value.twice", Some(item.span), why)
                        .label("bound again");
                    ok = false;
                } else {
                    out.push((tool.to_owned(), kind, field.to_owned()));
                }
            }
            _ => {
                let why = format!("{:?} is not `tool name: input field`", item.str());
                c.error("value.form", Some(item.span), why)
                    .help(format!("write it as {key} = [\"bash: command\"]"));
                ok = false;
            }
        }
    }
    ok
}

fn reports(c: &mut Check<'_>) -> Option<Vec<Kind>> {
    let items = c.need_list("reports", "a harness binding", "reports = [\"shell\"]")?;
    let mut out = Vec::new();
    let mut ok = true;
    for item in items {
        match Kind::parse(item.str()) {
            Some(kind) if !out.contains(&kind) => out.push(kind),
            Some(_) => {
                let why = format!("`reports` names {} twice", item.str());
                c.error("value.twice", Some(item.span), why)
                    .label("named again");
                ok = false;
            }
            None => {
                let why = format!("unknown kind {:?}", item.str());
                c.unknown_value(item.span, why, "not a kind", item.str(), &KINDS, '"');
                ok = false;
            }
        }
    }
    ok.then_some(out)
}

/// `shell_marker`: the name of an environment variable, or absent.
fn marker(c: &mut Check<'_>) -> Option<Option<String>> {
    let name = match c.text("shell_marker") {
        Field::Got(t) => t,
        Field::Absent => return Some(None),
        Field::Bad => return None,
    };
    let word = name.str();
    let ok = word
        .chars()
        .next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && word
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    if !ok {
        let why = format!("{word:?} is not an environment variable name");
        c.error("value.form", Some(name.span), why)
            .help("write it as shell_marker = \"CLAUDECODE\"".into());
        return None;
    }
    Some(Some(word.to_owned()))
}

/// The environment variables that say an agent host's shell is here: the
/// built-in binding's and every valid binding file's `shell_marker`.
pub fn markers(kb: &Path) -> Vec<String> {
    let mut out: Vec<String> = Binding::claude_code().shell_marker.into_iter().collect();
    let Ok(entries) = std::fs::read_dir(kb.join(DIR)) else {
        return out;
    };
    let mut files: Vec<_> = entries.flatten().collect();
    files.sort_by_key(|e| e.file_name());
    for e in files {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".toml") else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(e.path()) else {
            continue;
        };
        if let Ok(b) = check(&text, stem, &format!("{DIR}/{name}"))
            && let Some(m) = b.shell_marker
            && !out.contains(&m)
        {
            out.push(m);
        }
    }
    out
}

/// An optional string key: `Some(None)` absent, `None` bad.
fn optional(c: &mut Check<'_>, key: &str) -> Option<Option<String>> {
    match c.text(key) {
        Field::Got(t) => Some(Some(t.value.text)),
        Field::Absent => Some(None),
        Field::Bad => None,
    }
}

fn key_or(c: &mut Check<'_>, key: &str, default: &str) -> Option<String> {
    optional(c, key).map(|v| v.unwrap_or_else(|| default.to_owned()))
}

/// Parse and check one binding file whose name is `<stem>.toml`.
pub fn check(text: &str, stem: &str, path: &str) -> Result<Binding, Report> {
    let mut c = Check::read(path, text, "a harness binding");
    c.unknown_keys(&KEYS, &KEYS, "not a harness binding key");
    schema(&mut c, SCHEMA);
    let id = c.need_text("id", &format!("id = \"{stem}\""));
    let id = id.filter(|id| c.named("id", id, stem));
    let session = c.need_text("session", "session = \"session_id\"");
    let actor = optional(&mut c, "actor");
    let actor_type = optional(&mut c, "actor_type");
    let tool = key_or(&mut c, "tool", "tool_name");
    let input = key_or(&mut c, "input", "tool_input");
    let cwd = key_or(&mut c, "cwd", "cwd");
    let output = key_or(&mut c, "output", OUTPUT);
    let mut tools = Vec::new();
    let mut ok = true;
    for (key, kind) in LISTS {
        ok &= pairs(&mut c, key, kind, &mut tools);
    }
    let lines = extents(&mut c, &tools);
    let marker = marker(&mut c);
    let reports = reports(&mut c);
    let binding = (|| {
        ok.then_some(())?;
        Some(Binding {
            id: id?.value.text,
            session: session?.value.text,
            actor: actor?,
            actor_type: actor_type?,
            tool: tool?,
            input: input?,
            cwd: cwd?,
            tools,
            reports: reports?,
            output: output?,
            lines: lines?,
            shell_marker: marker?,
        })
    })();
    c.finish(binding)
}
