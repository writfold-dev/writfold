//! Reading one tool, skill or agent profile (#144, RFC
//! 2026-11-25-agent-vocabulary): every fault at its line and column, as for
//! every other file `kb lint` reads. Reading runs nothing and fetches
//! nothing; references between files are resolved by [`super::refs`].
use super::{Def, DefKind, Instructions};
use crate::defs::{Check, Field, Spanned, Text};
use crate::gate::def_check::{description, schema};
use crate::gate::places;
use std::path::Path;
use writfold_sources::diag::Report;

const TOOL_KEYS: [&str; 5] = ["schema", "id", "description", "contract", "called_by"];
const SKILL_KEYS: [&str; 10] = [
    "called_by",
    "schema",
    "id",
    "description",
    "tools",
    "plan",
    "needs",
    "applies_to",
    "instructions",
    "instructions_file",
];
const AGENT_KEYS: [&str; 15] = [
    "called_by",
    "schema",
    "id",
    "description",
    "skills",
    "tools",
    "packet",
    "model",
    "effort",
    "needs",
    "fuel",
    "tree",
    "askable",
    "instructions",
    "instructions_file",
];
/// `tree`'s values (#531).
pub const TREES: [&str; 2] = ["shared", "own"];
/// The effects an agent may be asked to name in `askable` (#552), the
/// harness's effect names; a test in the agent crate keeps them equal.
pub const EFFECTS: [&str; 13] = [
    "read", "write", "shell", "network", "kb", "gate", "plan", "skill", "spawn", "mail", "deliver",
    "publish", "ask",
];
/// `packet`'s values; `none` is the default.
pub const PACKETS: [&str; 2] = ["none", "required"];

fn keys(kind: DefKind) -> &'static [&'static str] {
    match kind {
        DefKind::Tool => &TOOL_KEYS,
        DefKind::Skill => &SKILL_KEYS,
        DefKind::Agent => &AGENT_KEYS,
    }
}

/// A tool id: a slug, or two slugs joined by one `.` (`repo.read`).
pub fn tool_id(id: &str) -> bool {
    let mut parts = id.split('.');
    let first = parts.next().is_some_and(crate::write::is_slug);
    let second = parts.next().is_none_or(crate::write::is_slug);
    first && second && parts.next().is_none()
}

fn id_ok(kind: DefKind, id: &str) -> bool {
    match kind {
        DefKind::Tool => tool_id(id),
        DefKind::Skill | DefKind::Agent => crate::write::is_slug(id),
    }
}

/// `id`: the file's stem, in its kind's grammar.
fn id(c: &mut Check<'_>, kind: DefKind, stem: &str) -> Option<String> {
    let id = c.need_text("id", &format!("id = \"{stem}\""))?;
    if id.str() == stem && id_ok(kind, stem) {
        return Some(id.value.text);
    }
    let why = match (id_ok(kind, id.str()), kind) {
        (false, DefKind::Tool) => format!(
            "a tool id is a slug, or two joined by one `.`, and {:?} is not",
            id.str()
        ),
        (false, _) => format!(
            "an {} id is a slug (lower-case letters, digits and -), and {:?} is not",
            kind.word(),
            id.str()
        ),
        (true, _) => format!("`id` is {:?}, but the file is named {stem}.toml", id.str()),
    };
    c.error("value.form", Some(id.span), why)
        .label("not this file's id");
    None
}

/// A list of ids, each in the grammar of the kind it names.
fn ids(c: &mut Check<'_>, key: &str, of: DefKind) -> Option<Vec<String>> {
    listed(c, key, &|id| id_ok(of, id), of.word())
}

/// `needs`: gate ids (slugs), each once (#154).
fn needs(c: &mut Check<'_>) -> Option<Vec<String>> {
    listed(c, "needs", &crate::write::is_slug, "gate")
}

fn listed(
    c: &mut Check<'_>,
    key: &str,
    ok: &dyn Fn(&str) -> bool,
    word: &str,
) -> Option<Vec<String>> {
    match c.list(key) {
        Field::Absent => Some(Vec::new()),
        Field::Bad => None,
        Field::Got(v) => each(c, key, v.value, ok, word),
    }
}

fn each(
    c: &mut Check<'_>,
    key: &str,
    items: Vec<Spanned<Text>>,
    ok: &dyn Fn(&str) -> bool,
    word: &str,
) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        if !ok(item.str()) {
            let why = format!("{:?} is not a {word} id", item.str());
            c.error("value.form", Some(item.span), why)
                .label("not an id");
            return None;
        }
        if out.contains(&item.value.text) {
            let why = format!("{:?} is listed twice in `{key}`", item.str());
            c.error("value.twice", Some(item.span), why).label("again");
            return None;
        }
        out.push(item.value.text);
    }
    Some(out)
}

/// Exactly one of `instructions` and `instructions_file`; the file is
/// relative to `top` (the repository or KB root holding the definition)
/// and stays inside it.
fn instructions(c: &mut Check<'_>, top: &Path) -> Option<Instructions> {
    let inline = c.text("instructions");
    let file = c.text("instructions_file");
    match (inline, file) {
        (Field::Bad, _) | (_, Field::Bad) => None,
        (Field::Got(text), Field::Absent) => Some(Instructions::Inline(text.value.text)),
        (Field::Absent, Field::Got(path)) => instructions_file(c, top, &path),
        (Field::Got(_), Field::Got(path)) => {
            let why = "write `instructions` or `instructions_file`, not both".into();
            c.error("value.conflict", Some(path.span), why)
                .label("both");
            None
        }
        (Field::Absent, Field::Absent) => {
            let add = "instructions = \"\"\"\n…\n\"\"\"";
            c.missing("instructions", "every skill and agent profile", add);
            None
        }
    }
}

fn instructions_file(c: &mut Check<'_>, top: &Path, path: &Spanned<Text>) -> Option<Instructions> {
    match places::resolve(top, path.str()) {
        Ok(_) => Some(Instructions::File(path.value.text.clone())),
        Err(why) => {
            let why = format!("instructions_file: {why}");
            c.error("value.form", Some(path.span), why)
                .label("not a file inside this repository");
            None
        }
    }
}

fn packet(c: &mut Check<'_>) -> Option<bool> {
    match c.text("packet") {
        Field::Absent => Some(false),
        Field::Bad => None,
        Field::Got(p) => match p.str() {
            "none" => Some(false),
            "required" => Some(true),
            other => {
                let why = format!("unknown packet {other:?}");
                c.unknown_value(p.span, why, "not a packet rule", other, &PACKETS, '"');
                None
            }
        },
    }
}

/// `fuel`: how many model requests a spawned profile gets (#531).
fn fuel(c: &mut Check<'_>) -> Option<Option<u64>> {
    match c.int("fuel", (1, 10_000), 20) {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(n) => Some(u64::try_from(n.value).ok()),
    }
}

/// `askable`: the effects the profile's child may ask the operator for
/// (#552), each a known effect once; absent says nothing, so the spawn's
/// own list stands. The parent's own set still narrows it.
fn askable(c: &mut Check<'_>) -> Option<Option<Vec<String>>> {
    match c.list("askable") {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(v) => each(c, "askable", v.value, &|e| EFFECTS.contains(&e), "effect").map(Some),
    }
}

/// `tree`: `shared` (the session's) or `own` (#531).
fn tree(c: &mut Check<'_>) -> Option<Option<String>> {
    match c.text("tree") {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(t) if TREES.contains(&t.str()) => Some(Some(t.value.text)),
        Field::Got(t) => {
            let why = format!("unknown tree {:?}", t.str());
            let shown = t.str().to_owned();
            c.unknown_value(t.span, why, "not a tree", &shown, &TREES, '"');
            None
        }
    }
}

fn optional(c: &mut Check<'_>, key: &str) -> Option<Option<String>> {
    match c.text(key) {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(v) => Some(Some(v.value.text)),
    }
}

fn contract(c: &mut Check<'_>, stem: &str) -> Option<super::contract::Contract> {
    use super::contract::Contract;
    let Field::Got(name) = c.text("contract") else {
        return None;
    };
    if stem == Contract::TOOL && name.str() == Contract::NAME {
        return Some(Contract::Read);
    }
    c.error(
        "value.form",
        Some(name.span),
        "only repo.read supports contract = \"repo.read/1\"".into(),
    )
    .label("unsupported tool contract");
    None
}

fn applies_to(c: &mut Check<'_>) -> Option<Vec<String>> {
    match c.list("applies_to") {
        Field::Absent => Some(Vec::new()),
        Field::Bad => None,
        Field::Got(v) => crate::gate::def_check::globs(c, &v.value, "applies_to")
            .then(|| v.value.into_iter().map(|p| p.value.text).collect()),
    }
}

struct KindFields {
    tools: Option<Vec<String>>,
    skills: Option<Vec<String>>,
    plan: Option<Option<String>>,
    packet: Option<bool>,
    model: Option<Option<String>>,
    effort: Option<Option<String>>,
    fuel: Option<Option<u64>>,
    tree: Option<Option<String>>,
    askable: Option<Option<Vec<String>>>,
    instructions: Option<Instructions>,
}

fn kind_fields(c: &mut Check, kind: DefKind, top: &Path) -> KindFields {
    let mut f = KindFields {
        tools: Some(Vec::new()),
        skills: Some(Vec::new()),
        plan: Some(None),
        packet: Some(false),
        model: Some(None),
        effort: Some(None),
        fuel: Some(None),
        tree: Some(None),
        askable: Some(None),
        instructions: Some(Instructions::None),
    };
    match kind {
        DefKind::Tool => {}
        DefKind::Skill => {
            f.tools = ids(c, "tools", DefKind::Tool);
            f.plan = optional(c, "plan");
            f.instructions = instructions(c, top);
        }
        DefKind::Agent => {
            f.skills = ids(c, "skills", DefKind::Skill);
            f.tools = ids(c, "tools", DefKind::Tool);
            f.packet = packet(c);
            f.model = optional(c, "model");
            f.effort = optional(c, "effort");
            f.fuel = fuel(c);
            f.tree = tree(c);
            f.askable = askable(c);
            f.instructions = instructions(c, top);
        }
    }
    f
}

/// Parse and check one definition of `kind` from `text` (shown as
/// `shown`), held under `top`.
pub fn check(
    kind: DefKind,
    text: &str,
    stem: &str,
    shown: &str,
    top: &Path,
) -> Result<Def, Report> {
    let mut c = Check::read(shown, text, kind.what());
    c.unknown_keys(keys(kind), &AGENT_KEYS, kind.not_a_key());
    schema(&mut c, kind.schema());
    crate::defs::called_by::check(&mut c);
    let id = id(&mut c, kind, stem);
    let description = description(&mut c);
    let contract = matches!(kind, DefKind::Tool)
        .then(|| contract(&mut c, stem))
        .flatten();
    let wants = match kind {
        DefKind::Tool => Some(Vec::new()),
        DefKind::Skill | DefKind::Agent => needs(&mut c),
    };
    let applies = match kind {
        DefKind::Skill => applies_to(&mut c),
        DefKind::Tool | DefKind::Agent => Some(Vec::new()),
    };
    let f = kind_fields(&mut c, kind, top);
    let built = (|| {
        Some(Def {
            kind,
            id: id?,
            description: description?,
            contract,
            tools: f.tools?,
            skills: f.skills?,
            plan: f.plan?,
            packet: f.packet?,
            model: f.model?,
            effort: f.effort?,
            needs: wants?,
            fuel: f.fuel?,
            tree: f.tree?,
            askable: f.askable?,
            applies_to: applies?,
            instructions: f.instructions?,
            shown: shown.to_owned(),
            top: top.to_path_buf(),
        })
    })();
    c.finish(built)
}
