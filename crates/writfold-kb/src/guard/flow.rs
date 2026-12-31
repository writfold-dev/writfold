//! `.writfold/flows/<id>.toml` (`writfold-flow/1`, #721, RFC
//! 2026-12-19-flows): rows that compile to guard rules. A `[[before]]` row
//! is a `pre-tool-use` rule and a `[[stop]]` row a blocking `stop` rule, scoped
//! by what the turn did when it carries scope keys (#754); a
//! row copies its scope keys and requirements, never passes anything,
//! never names actors before a call, and never audits without an end. The
//! compile is [`writfold_core::flow::row_rule`]'s refusals, then the rule
//! reader's own checks over the row written as a rule, so a row means what
//! the same rule file would. The rule of row `guideline` in flow `change`
//! is `change.guideline`, shown at the flow file.
use super::rules::{self, Rule};
use crate::defs::{Check, Field, Problem};
use std::path::{Path, PathBuf};
use writfold_core::flow::{Place, Say, row_rule};
use writfold_sources::defs::{Dialect, Slot};
use writfold_sources::diag::{Report, Span};

/// The flows directory beside `guards/`.
pub const DIR: &str = ".writfold/flows";
/// The schema of a flow file.
pub const SCHEMA: &str = "writfold-flow/1";

const TOP: [&str; 6] = [
    "schema",
    "id",
    "title",
    "words",
    "steps",
    "no_guideline_for",
];
const STEP: [&str; 7] = [
    "id",
    "needs_flow",
    "skill",
    "gates",
    "owes",
    "reads",
    "writes",
];
const BEFORE: [&str; 16] = [
    "id",
    "say",
    "kinds",
    "tools",
    "commands",
    "command_has",
    "command_lacks",
    "paths",
    "repos",
    "spawns",
    "require",
    "action",
    "saw_since",
    "saw_by",
    "mode",
    "audit_until",
];
const STOP: [&str; 16] = [
    "id",
    "say",
    "kinds",
    "tools",
    "commands",
    "command_has",
    "command_lacks",
    "paths",
    "repos",
    "spawns",
    "require",
    "limit",
    "repeat",
    "agents",
    "mode",
    "audit_until",
];

/// One compiled row.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub before: bool,
    /// The row's own sentence, or empty.
    pub say: String,
    pub rule: Rule,
}

/// One declared step in a flow (`[[step]]`, #1886).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StepDef {
    pub id: String,
    /// Sub-flow unfolded in place of this step (`needs_flow = "NAME"`).
    pub needs_flow: Option<String>,
    /// Skill loaded by the host when this step is current (`skill = "NAME"`).
    pub skill: Option<String>,
    /// Gates evaluated when this step ends or before a guarded act.
    pub gates: Vec<String>,
    /// Earlier steps this step owes.
    pub owes: Vec<String>,
    /// Subject path globs read/checked by this step.
    pub reads: Vec<String>,
    /// Subject path globs this step may write.
    pub writes: Vec<String>,
}

/// One flow file, read.
#[derive(Clone, Debug)]
pub struct Flow {
    pub id: String,
    pub title: String,
    pub path: String,
    /// Declared trigger words for host-side matching (no model call, #1883).
    pub words: Vec<String>,
    /// Ordered step IDs for the status-line pipeline (#1883).
    pub steps: Vec<String>,
    /// Structured step definitions (`[[step]]`, #1886).
    pub step_defs: Vec<StepDef>,
    /// File path globs exempt from the uncovered-guideline lint (#1885).
    pub no_guideline_for: Vec<String>,
    pub rows: Vec<Row>,
}

/// The raw source of one entry: its key through its value.
fn raw(text: &str, key: Span, value: Span) -> &str {
    text.get(key.start as usize..value.end as usize)
        .unwrap_or_default()
}

/// The row written as a rule file.
fn rule_text(c: &Check<'_>, text: &str, before: bool) -> String {
    let mut out = String::from("schema = \"writfold-guard-rule/1\"\n");
    out.push_str(match before {
        true => "event = \"pre-tool-use\"\n",
        false => "event = \"stop\"\naction = \"block\"\n",
    });
    // A [[before]] row with no `action` denies.
    if before && c.doc.get("action").is_none() {
        out.push_str("action = \"deny\"\n");
    }
    for e in &c.doc.entries {
        if matches!(e.key.value.as_str(), "id" | "say") {
            continue;
        }
        if let Slot::Value(v) = &e.value {
            out.push_str(raw(text, e.key.span, v.span));
            out.push('\n');
        }
    }
    out
}

/// What a row may not say, in its own words.
fn refused(c: &mut Check<'_>, before: bool) -> bool {
    let mut bad = false;
    if before && let Some(e) = c.doc.get("agents") {
        let span = Some(e.key.span);
        let why = "`agents` is not used by a [[before]] row: a requirement on an effect holds whoever makes it"
            .to_owned();
        c.error("flow.row-agents", span, why).help(
            "an exemption for an actor is a hand-written rule that says so in its own file".into(),
        );
        bad = true;
    }
    if c.doc.get("require").is_none() {
        let why = "a row that owes nothing is prose".to_owned();
        c.error("flow.row-empty", None, why)
            .help("add `require = [...]`, or take the row out".into());
        bad = true;
    }
    let audit = c.text("mode").got().is_some_and(|m| m.str() == "audit");
    if audit && c.doc.get("audit_until").is_none() {
        let span = c.key_span("mode");
        let why = "`mode = \"audit\"` without `audit_until`: an exemption ends".to_owned();
        c.error("flow.row-audit", span, why)
            .help("add audit_until = \"YYYY-MM-DD\"".into());
        bad = true;
    }
    bad
}

fn row(c: &mut Check<'_>, text: &str, (before, flow, path): (bool, &str, &str)) -> Option<Row> {
    let known: &[&str] = if before { &BEFORE } else { &STOP };
    c.unknown_keys(known, known, "not a flow row key");
    let id = c.need_text("id", "id = \"name\"")?;
    if !writfold_sources::defs::is_slug(id.str()) {
        let why = format!("a row `id` is a slug, and {:?} is not", id.str());
        c.error("value.form", Some(id.span), why);
        return None;
    }
    let say = match c.text("say") {
        Field::Got(s) => s.str().trim().to_owned(),
        Field::Absent => String::new(),
        Field::Bad => return None,
    };
    if refused(c, before) {
        return None;
    }
    let mut synth = rule_text(c, text, before);
    if !say.is_empty() {
        synth.push_str(&format!("description = {:?}\n", say));
    }
    let stem = format!("{flow}-{}", id.str());
    synth.push_str(&format!("id = \"{stem}\"\n"));
    let mut rule = match rules::parse(&synth, &stem, "") {
        Ok(rule) => rule,
        Err(report) => {
            let why = format!("row {}: {}", id.str(), Check::why(&report));
            c.error("flow.row-rule", Some(id.span), why);
            return None;
        }
    };
    let place = if before { Place::Before } else { Place::Stop };
    let audited = rule.mode == writfold_core::guard::Mode::Audit;
    let scope: Vec<u32> = (0..u32::try_from(rule.tools.len()).unwrap_or(0)).collect();
    let require: Vec<u32> = (0..u32::try_from(rule.require.len()).unwrap_or(0)).collect();
    let until = rule.audit_until.as_ref().map(|_| 0);
    let says = if rule.action == writfold_core::guard::Action::Ask {
        Say::Ask
    } else {
        Say::Default
    };
    // The proved compile is the gate: a row it refuses is not a rule.
    row_rule(
        place,
        says,
        !rule.agents.is_empty(),
        &scope,
        &require,
        audited,
        until,
    )?;
    rule.id = format!("{flow}.{}", id.str());
    rule.path = path.to_owned();
    Some(Row {
        id: id.str().to_owned(),
        before,
        say,
        rule,
    })
}

fn step_def(c: &mut Check<'_>) -> Option<StepDef> {
    c.unknown_keys(&STEP, &STEP, "not a flow step key");
    let id = c.need_text("id", "id = \"name\"")?;
    if !writfold_sources::defs::is_slug(id.str()) {
        let why = format!("a step `id` is a slug, and {:?} is not", id.str());
        c.error("value.form", Some(id.span), why);
        return None;
    }
    let needs_flow = match c.text("needs_flow") {
        Field::Got(s) => Some(s.str().trim().to_owned()),
        Field::Absent => None,
        Field::Bad => return None,
    };
    let skill = match c.text("skill") {
        Field::Got(s) => Some(s.str().trim().to_owned()),
        Field::Absent => None,
        Field::Bad => return None,
    };
    let gates = optional_list(c, "gates")?;
    let owes = optional_list(c, "owes")?;
    let reads = optional_list(c, "reads")?;
    let writes = optional_list(c, "writes")?;
    Some(StepDef {
        id: id.str().to_owned(),
        needs_flow,
        skill,
        gates,
        owes,
        reads,
        writes,
    })
}

/// Read one flow file whose name is `<stem>.toml`, shown at `path`.
pub fn read(text: &str, stem: &str, path: &str) -> Result<Flow, Report> {
    let mut c = Check::read_in(path, text, "a flow", Dialect::Rows);
    c.unknown_keys(&TOP, &TOP, "not a flow key");
    crate::gate::def_check::schema(&mut c, SCHEMA);
    let id = c.need_text("id", &format!("id = \"{stem}\""));
    let id = id.filter(|id| c.named("id", id, stem));
    let title = match c.text("title") {
        Field::Got(t) => Some(Some(t)),
        Field::Absent => Some(None),
        Field::Bad => None,
    };
    let words = optional_list(&mut c, "words");
    let steps = optional_list(&mut c, "steps");
    let no_guideline_for = optional_list(&mut c, "no_guideline_for");
    let mut rows: Vec<Row> = Vec::new();
    let mut step_defs: Vec<StepDef> = Vec::new();
    let table_count = c.doc.tables.len();
    for at in 0..table_count {
        let (name, header, is_row) = (
            c.doc.tables[at].name(),
            c.doc.tables[at].header,
            c.doc.tables[at].row,
        );
        let before = is_row && name == "before";
        let stop = is_row && name == "stop";
        let step = is_row && name == "step";
        if !before && !stop && !step {
            let why = format!(
                "`[{name}]` is not a flow table: rows are [[step]], [[before]] and [[stop]]"
            );
            c.error("key.unknown", Some(header), why);
            continue;
        }
        if step {
            if let Some(found) = c.within(at, "a flow step", step_def).flatten() {
                if step_defs.iter().any(|s| s.id == found.id) {
                    let why = format!("step id {} is used twice", found.id);
                    c.error("flow.step-twice", Some(header), why);
                } else {
                    step_defs.push(found);
                }
            }
            continue;
        }
        let flow = id.as_ref().map_or("flow", |i| i.str()).to_owned();
        if let Some(found) = c
            .within(at, "a flow row", |c| row(c, text, (before, &flow, path)))
            .flatten()
        {
            if rows.iter().any(|r| r.id == found.id) {
                let why = format!("row id {} is used twice", found.id);
                c.error("flow.row-twice", Some(header), why);
            } else {
                rows.push(found);
            }
        }
    }
    let built = id
        .zip(title)
        .zip(words)
        .zip(steps)
        .zip(no_guideline_for)
        .map(|((((id, title), words), steps), no_guideline_for)| Flow {
            id: id.str().to_owned(),
            title: title.map_or_else(String::new, |t| t.str().to_owned()),
            path: path.to_owned(),
            words,
            steps,
            step_defs,
            no_guideline_for,
            rows,
        });
    c.finish(built)
}

fn optional_list(c: &mut Check<'_>, key: &str) -> Option<Vec<String>> {
    match c.list(key) {
        Field::Absent => Some(Vec::new()),
        Field::Bad => None,
        Field::Got(v) => Some(v.value.into_iter().map(|t| t.value.text).collect()),
    }
}

/// Every flow's rules of a flows directory, and every file that does not
/// parse.
pub fn load(dir: &Path, shown: &str) -> (Vec<Flow>, Vec<Problem>) {
    let (mut flows, mut problems) = (Vec::new(), Vec::new());
    let (_, mut names, why) = crate::gate::discover::classify(dir, crate::gate::discover::list);
    if let Some(why) = why {
        problems.push(crate::gate::discover::unlisted(DIR, shown, &why));
    }
    names.retain(|n| n.ends_with(".toml") && !n.starts_with('.'));
    names.sort();
    for name in names {
        let stem = name.trim_end_matches(".toml");
        let path = format!("{shown}/{name}");
        let read = crate::defs::read_text(&dir.join(&name), &path).and_then(|text| {
            read(&text, stem, &path).map_err(|report| Problem {
                path: path.clone(),
                report,
            })
        });
        match read {
            Ok(flow) => flows.push(flow),
            Err(problem) => problems.push(problem),
        }
    }
    (flows, problems)
}

/// The flows directory beside a guards directory, and how it is shown.
pub fn beside(guards: &Path, shown: &str) -> (PathBuf, String) {
    let dir = guards
        .parent()
        .map_or_else(PathBuf::new, |p| p.join("flows"));
    let shown = shown
        .strip_suffix("guards")
        .map_or_else(|| DIR.to_owned(), |head| format!("{head}flows"));
    (dir, shown)
}
