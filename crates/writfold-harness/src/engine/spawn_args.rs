//! What a spawn call asks for besides its task (#526): `args` is the task
//! text, or a JSON object with `task`, `tree` (`"own"` or `"shared"`) and
//! `write` (a boolean) and `askable` (the effects the child may ask the
//! operator for, #552). Anything else is the task as written.
use crate::id::AgentId;
use crate::profile::{ALL_ACTS, Profile, child_asks, meet_acts};
use crate::tool::{Coverage, Outcome, Receipt, Status};
use crate::turn::Ended;
use writfold_core::native::{authority::Act, fleet::Admit, grants};

/// A spawn's task and what it asks for.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Options {
    pub task: String,
    /// It asks to write.
    pub write: bool,
    /// It asks for a tree of its own.
    pub own: bool,
    /// The effects it may ask the operator for, by name (#552).
    pub askable: Vec<String>,
    /// The model and the effort it names for the child (#975).
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The model requests it names for the child (#525).
    pub requests: Option<u64>,
    /// Start in the background, owned by the caller's turn (#1839).
    pub background: bool,
    /// Optional deadline in seconds for the child's turn (#1839).
    pub seconds: Option<u64>,
    /// Request operator approval of the child's bound beforehand (#1747).
    pub bound: bool,
    /// Optional explicit tool list narrowing the child/step bound (#1747).
    pub tools: Vec<String>,
    /// Optional call-count cap for the bound (#1747).
    pub max_calls: Option<u64>,
    /// Optional plan step ID when this spawn runs a bounded plan step (#1747).
    pub step: Option<String>,
}

/// The options in `args`. A tree of its own implies write unless `write`
/// says otherwise.
pub fn options(args: &str) -> Options {
    let plain = || Options {
        task: args.to_owned(),
        ..Options::default()
    };
    let Some(body) = args
        .trim()
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return plain();
    };
    let mut texts = std::collections::BTreeMap::new();
    let mut write = None;
    let mut opts = Options::default();
    let mut chars = body.chars().peekable();
    loop {
        skip(&mut chars, |c| c.is_whitespace() || c == ',');
        if chars.peek().is_none() {
            break;
        }
        let Some(key) = string(&mut chars) else {
            return plain();
        };
        skip(&mut chars, char::is_whitespace);
        if chars.next() != Some(':') {
            return plain();
        }
        skip(&mut chars, char::is_whitespace);
        if chars.peek() == Some(&'[') {
            let Some(names) = list(&mut chars) else {
                return plain();
            };
            if key == "askable" {
                opts.askable = names;
            } else if key == "tools" {
                opts.tools = names;
            }
        } else if chars.peek() == Some(&'"') {
            let Some(text) = string(&mut chars) else {
                return plain();
            };
            texts.insert(key, text);
        } else {
            let word: String =
                std::iter::from_fn(|| chars.next_if(|c| c.is_alphanumeric())).collect();
            if !super::place::apply_scalar_opt(&key, &word, &mut opts, &mut write) {
                return plain();
            }
        }
    }
    opts.own = texts.get("tree").is_some_and(|tree| tree == "own");
    opts.write = write.unwrap_or(opts.own);
    opts.task = texts.remove("task").unwrap_or_default();
    opts.model = texts.remove("model");
    opts.effort = texts.remove("effort");
    opts.step = texts.remove("step");
    opts
}

/// A JSON array of strings, from its `[`; none if it is not one.
fn list(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<Vec<String>> {
    chars.next();
    let mut names = Vec::new();
    loop {
        skip(chars, |c| c.is_whitespace() || c == ',');
        if chars.next_if_eq(&']').is_some() {
            return Some(names);
        }
        names.push(string(chars)?);
    }
}

fn skip(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, skipped: impl Fn(char) -> bool) {
    while chars.next_if(|c| skipped(*c)).is_some() {}
}

/// One JSON string, unescaped; none if it is not closed or not a string.
fn string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    if chars.next()? != '"' {
        return None;
    }
    let mut text = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(text),
            '\\' => match chars.next()? {
                'n' => text.push('\n'),
                't' => text.push('\t'),
                'r' => text.push('\r'),
                'u' => {
                    let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                    text.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                other => text.push(other),
            },
            other => text.push(other),
        }
    }
}

/// #1838: agent names must be valid lowercase ASCII slugs (1..=32,
/// starting with a letter, `[a-z0-9-]`), and never `main`.
pub(super) fn check_slug(former_addresses: bool, subject: &str) -> Result<(), String> {
    if !former_addresses
        && (!writfold_core::native::names::is_slug(subject.as_bytes()) || subject == "main")
    {
        return Err(format!(
            "not started: {subject:?} is not a valid agent name; names must be 1 to 32 lower-case ASCII letters, digits or `-`, starting with a letter, and not `main`"
        ));
    }
    Ok(())
}

/// What a child may ask the operator for: what the spawn named (or its
/// profile's list) met with what its parent may ask for, nothing by default
/// (#552, #1353); and the spawn result's line saying so.
pub(super) fn askable_for(
    theirs: &[Act],
    parent_spawn: bool,
    (named, declared): (&[String], Option<&[Act]>),
) -> (Vec<Act>, String) {
    let named = crate::profile::acts_named(named.iter().map(String::as_str)).unwrap_or_default();
    let named = match declared {
        None => named,
        Some(declared) if named.is_empty() => declared.to_vec(),
        Some(declared) => meet_acts(&named, declared),
    };
    let askable: Vec<Act> = ALL_ACTS
        .into_iter()
        .filter(|act| grants::askable_meet(parent_spawn, theirs.contains(act), named.contains(act)))
        .collect();
    let (given, all) = (
        crate::profile::effect_names(&askable),
        crate::profile::effect_names(&named),
    );
    let dropped: Vec<&str> = all.into_iter().filter(|n| !given.contains(n)).collect();
    (askable, asking_line(&given, &dropped))
}

/// The child's status is known before its report is sealed, counted or judged.
pub(super) fn child_status(how: Ended) -> Status {
    match how {
        Ended::Settled => Status::Ok,
        Ended::Unsettled | Ended::Declined | Ended::Held | Ended::Interrupted => Status::Error,
    }
}

/// A report, with the agent's host-assigned address as the receipt's source (#1838).
pub(super) fn reported(status: Status, text: String, from: Option<&str>) -> Outcome {
    Outcome {
        did: Vec::new(),
        pictures: Vec::new(),
        status,
        text,
        receipt: Receipt {
            record: None,
            source: from.map(|address| format!("agent:{address}")),
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

/// The acts a child holds: what it asked for met with its parent's, with
/// `Act::Plan` only when lent and `Act::Write` only when fleet admitted it.
pub(super) fn child_held(
    asks: &[Act],
    parent_held: &[Act],
    lent: Option<(bool, bool)>,
    admitted: Admit,
) -> Vec<Act> {
    let mut held = if lent.is_some() {
        meet_acts(asks, parent_held)
    } else {
        child_asks()
    };
    if !lent.is_some_and(|(_, kid_plan)| kid_plan) {
        held.retain(|act| *act != Act::Plan);
    }
    if matches!(admitted, Admit::Lend | Admit::Own) {
        if !held.contains(&Act::Write) {
            held.push(Act::Write);
        }
    } else {
        held.retain(|act| *act != Act::Write);
    }
    held
}

/// What a spawn's result says of what the child may ask the operator for,
/// and what it asked for and was not given (#552).
pub(super) fn asking_line(given: &[&str], dropped: &[&str]) -> String {
    let said = |names: &[&str]| match names {
        [] => "nothing".to_owned(),
        _ => names.join(", "),
    };
    let mut line = format!("it may ask the operator for: {}", said(given));
    if !dropped.is_empty() {
        line.push_str(&format!(" (dropped: {})", said(dropped)));
    }
    line
}

/// What the child asks for: its profile's, or the plain child's.
pub(super) fn asked(
    options: &mut super::spawn_args::Options,
    profile: Option<&Profile>,
) -> Vec<Act> {
    match profile {
        Some(profile) => {
            options.own |= profile.own;
            options.write |= profile.asks.contains(&Act::Write) || profile.own;
            profile.asks.clone()
        }
        None => child_asks()
            .into_iter()
            .filter(|act| *act != Act::Write)
            .collect(),
    }
}

/// Why a spawn is not started, if it is: the budget's reason first, then the
/// grants, then the tree's.
pub(super) fn refusal(
    budget: Option<&str>,
    lent: bool,
    admitted: Admit,
    mayless: bool,
    own: bool,
) -> Option<String> {
    match (budget, lent, admitted) {
        (Some(why), ..) => Some(why.to_owned()),
        (None, false, _) => Some("this agent is not granted to spawn".to_owned()),
        (None, _, Admit::Refuse) if mayless => {
            Some("this agent may not write, so it cannot give write".to_owned())
        }
        (None, _, Admit::Refuse) => Some(
            "the shared tree has a writer; next: spawn it in a tree of its own, with {\"tree\": \"own\"}"
                .to_owned(),
        ),
        (None, _, Admit::Own) if !own => Some(
            "a tree of its own needs the work tree to be in a Git repository, and it is not; next: spawn it without write, or wait for the writer"
                .to_owned(),
        ),
        _ => None,
    }
}

/// Fresh initial state for a newly added agent.
pub(super) fn new_agent(
    address: String,
    former: String,
    parent: Option<(AgentId, crate::id::CallId)>,
    budget: writfold_core::native::budget::Budget,
    held: Vec<Act>,
) -> super::Agent {
    super::Agent {
        address,
        former,
        lacks: crate::profile::lacks_from(&held),
        askable: held,
        finished: false,
        life: super::lifecycle::AgentLife::for_new(parent),
        unchecked: None,
        hold: None,
        parent,
        turn: crate::turn::IDLE,
        batch: writfold_core::native::batch::empty(),
        calls: Vec::new(),
        budget,
        sharing: (0, 0),
        tree: super::Tree::Shared,
        spent: false,
        warned: false,
        asked: None,
        unwritten: 0,
        released: Vec::new(),
        resume_note: None,
        reads: Default::default(),
        reading: None,
        paid: false,
        cut_tried: false,
        left: 0,
        prompt_brings: None,
        deadline: None,
        last_text: String::new(),
        tail: String::new(),
        said_before: String::new(),
        tally: Default::default(),
        cut: String::new(),
        used: crate::event::Spent {
            granted: parent.is_some().then_some(budget.granted),
            ..crate::event::Spent::default()
        },
        context: None,
        prompt: None,
        prompts: Vec::new(),
        stopped: Vec::new(),
        owed: None,
        brought: Vec::new(),
        carried: Vec::new(),
        passed_owed: Vec::new(),
    }
}

/// The longest name a child is given for one that was not plain.
const NAME: usize = 32;

/// What a screen calls an agent: a child by its plain name.
pub fn shown(parent: Option<AgentId>, name: &str) -> String {
    match parent {
        Some(_) => plain(name),
        None => name.to_owned(),
    }
}

/// What a child is called, for the name asked: in its address and on screen.
/// A name of letters, digits, `-` and `_` is its own, as every profile ID
/// is. Any other has the rest turned into `-`, so no name holds the `/` or
/// `#` an address is made with; nothing left, or `main`, is `agent`.
/// Profiles, rules and records read the name as asked.
pub fn plain(name: &str) -> String {
    let fine = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if name != "main" && name.chars().all(fine) && name.chars().any(|c| c != '-') {
        return name.to_owned();
    }
    let kept: String = (name.chars())
        .map(|c| if fine(c) { c } else { '-' })
        .collect();
    let words: Vec<&str> = kept.split('-').filter(|word| !word.is_empty()).collect();
    let short: String = words.join("-").chars().take(NAME).collect();
    match short.trim_end_matches('-') {
        "" | "main" => "agent".to_owned(),
        word => word.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_the_task_and_asks_for_nothing() {
        let got = options("review the diff");
        assert_eq!(
            got,
            Options {
                task: "review the diff".into(),
                write: false,
                own: false,
                askable: Vec::new(),
                model: None,
                effort: None,
                requests: None,
                background: false,
                seconds: None,
                bound: false,
                tools: Vec::new(),
                max_calls: None,
                step: None,
            }
        );
    }

    #[test]
    fn a_json_object_names_the_task_and_what_it_asks_for() {
        let got = options(r#"{"task": "fix \"a\"\nthen b", "tree": "own"}"#);
        assert_eq!(got.task, "fix \"a\"\nthen b");
        assert!(got.own && got.write);
        let got = options(r#"{"task":"x","write":true}"#);
        assert!(got.write && !got.own);
        let got = options(r#"{"task":"x","model":"small","effort":"low"}"#);
        assert_eq!(got.model.as_deref(), Some("small"));
        assert_eq!(got.effort.as_deref(), Some("low"));
        let got = options(r#"{"task":"x","requests":40}"#);
        assert_eq!((got.task.as_str(), got.requests), ("x", Some(40)));
        let got = options(r#"{"task":"x","tree":"own","write":false}"#);
        assert!(got.own && !got.write);
    }

    #[test]
    fn a_list_names_what_the_child_may_ask_for() {
        let got = options(r#"{"task":"x","askable":["write", "network"]}"#);
        assert_eq!(got.askable, vec!["write".to_owned(), "network".to_owned()]);
        assert_eq!(options(r#"{"task":"x"}"#).askable, Vec::<String>::new());
        assert_eq!(options(r#"{"task":"x","askable":[]}"#).askable.len(), 0);
    }

    #[test]
    fn a_broken_object_is_the_task_as_written() {
        for args in [r#"{"task": "x"#, "{task: x}", r#"{"task" "x"}"#] {
            assert_eq!(options(args).task, args);
        }
    }
}
