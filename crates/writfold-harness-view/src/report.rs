//! `/status` and `/usage` (#850): one row per fact, from the scene and from
//! what the host holds. A fact that is not known is left out, and no number
//! here is an estimate.
//!
//! Narrow: a row that does not fit says its short form, then an agent's
//! name is cut, then the text wraps by word under itself. A number is never
//! cut.
use crate::{
    layout::{self, Look, Room},
    line::{Line, Tone},
    live,
    models::{Known, tokens},
    scene::{AgentRow, Block, Fact, Scene},
    status::percent,
};
use writfold_harness::{
    event::ModelChoice,
    id::AgentId,
    standings::{Reach, Standings},
};

/// The longest label that is not a name: labels are never cut.
const LABEL: usize = 12;
/// How much of an agent's name a row keeps where there is room.
const NAME: usize = 20;

fn cells(text: &str, room: Room) -> usize {
    text.chars().map(room.measure).sum()
}

/// `label`, cut with `…` and filled to `width` cells.
fn column(label: &str, width: usize, room: Room) -> String {
    let mut text = label.to_owned();
    while cells(&text, room) > width {
        let kept = text.trim_end_matches('…').chars().count();
        text = text.chars().take(kept.saturating_sub(1)).collect();
        text.push('…');
    }
    let blank = width.saturating_sub(cells(&text, room));
    format!("  {text}{}  ", " ".repeat(blank))
}

pub(crate) fn lines(out: &mut Vec<Line>, block: &Block, room: Room) {
    let title = Look::new("· ", "  ", Tone::Dim, Tone::Dim);
    layout::rows(out, title, &block.head, room);
    let longest = (block.facts.iter())
        .map(|fact| cells(&fact.label, room))
        .max()
        .unwrap_or(0);
    let left = |width: usize| room.width.saturating_sub(width.saturating_add(4));
    let fits = |width: usize| {
        (block.facts.iter()).all(|fact| {
            let short = fact.short.as_ref().unwrap_or(&fact.text);
            cells(short, room) <= left(width)
        })
    };
    let wide = longest.min(NAME);
    let width = if fits(wide) { wide } else { longest.min(LABEL) };
    let rest = " ".repeat(width.saturating_add(4));
    for fact in &block.facts {
        let short = fact.short.as_ref().unwrap_or(&fact.text);
        let text = match cells(&fact.text, room) <= left(width) {
            true => &fact.text,
            false => short,
        };
        let label = column(&fact.label, width, room);
        layout::rows(
            out,
            Look::new(&label, &rest, Tone::Dim, Tone::Dim),
            text,
            room,
        );
    }
}

fn fact(label: &str, text: impl Into<String>) -> Fact {
    Fact {
        label: label.to_owned(),
        text: text.into(),
        short: None,
    }
}

fn plural(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

/// How requests are paid for, in words the operator may read: never a key,
/// a token or a part of one.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Plan {
    /// The page where the provider shows and limits the plan's use.
    pub page: String,
    /// The last request refused for the plan's limit: the agent, the
    /// request's number and the provider's words.
    pub refused: Option<(String, u64, String)>,
}

/// What `/usage` needs beyond the scene.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Meter {
    pub window: Option<u64>,
    /// Where a cut is due, in tokens; zero never.
    pub cut_at: u64,
    pub plan: Option<Plan>,
}

/// `41.2k`: as an agent's row says it, without the word.
fn short(count: u64) -> String {
    live::tokens(count).trim_end_matches(" tokens").to_owned()
}

fn agent(row: &AgentRow) -> Fact {
    let spent = &row.spent;
    let requests = match spent.granted {
        Some(granted) => format!("{} of {granted} requests", spent.requests),
        None => {
            let word = if spent.requests == 1 { "" } else { "s" };
            format!("{} request{word}", spent.requests)
        }
    };
    let used = spent.used;
    let said = |with_cache: bool| {
        let cached = used.cached.filter(|_| with_cache);
        let cached = cached.map(|count| format!(", {} of them cached", short(count)));
        let input = (used.input).map(|n| format!("{} in{}", short(n), cached.unwrap_or_default()));
        let output = used.output.map(|n| format!("{} out", short(n)));
        let parts: Vec<String> = input.into_iter().chain(output).collect();
        let parts = match (parts.is_empty(), used.total) {
            (false, _) => parts.join(" · "),
            (true, Some(total)) => live::tokens(total),
            (true, None) => "not reported".to_owned(),
        };
        format!("{requests} · {parts}")
    };
    Fact {
        label: row.name.clone(),
        text: said(true),
        short: used.cached.map(|_| said(false)),
    }
}

fn context(used: Option<u64>, meter: &Meter) -> Fact {
    let mut parts = match (used, meter.window) {
        (Some(used), Some(window)) => {
            let full = percent(used, window).map(|full| format!("{full}%"));
            let held = format!("{} of {} tokens", short(used), tokens(window));
            std::iter::once(held).chain(full).collect()
        }
        (Some(used), None) => vec![
            live::tokens(used),
            "window not known for this model".to_owned(),
        ],
        (None, _) => vec!["not reported".to_owned()],
    };
    if meter.cut_at > 0 {
        parts.push(format!("a cut is due at {}", tokens(meter.cut_at)));
    }
    fact("context", parts.join(" · "))
}

/// The rows of `/usage`.
pub fn usage(scene: &Scene, meter: &Meter) -> (&'static str, Vec<Fact>) {
    let asked: Vec<&AgentRow> = (scene.agents.iter())
        .filter(|row| row.spent.requests > 0)
        .collect();
    if asked.is_empty() {
        return ("usage · no request yet this session", Vec::new());
    }
    let mut facts = vec![context(scene.context(AgentId::MAIN), meter)];
    facts.extend(asked.into_iter().map(agent));
    if let Some(plan) = &meter.plan {
        let text = format!("Using ChatGPT plan · usage and limits: {}", plan.page);
        facts.push(fact("plan", text));
        if let Some((name, request, words)) = &plan.refused {
            let text = format!("request {request} of {name} was refused: {words}");
            facts.push(fact("", text));
        }
    }
    ("usage · as the provider reported it", facts)
}

/// What `/status` needs beyond the scene.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Stands {
    pub signed_in: String,
    pub model: Option<ModelChoice>,
    pub known: Known,
    pub session: String,
    pub resumed: bool,
    pub run: String,
    /// The open step, from 1, and how many there are.
    pub step: Option<(usize, usize)>,
    pub kb: String,
    /// The policy the session is pinned to; none when none is configured.
    pub pin: Option<String>,
    pub rules: usize,
    pub modes: usize,
    pub sandbox: String,
    pub roots: usize,
    pub files: Vec<String>,
    pub standings: Standings,
}

/// The standing of each effect in this mode.
fn effects(standings: &Standings, confirm: bool) -> String {
    let mode = if confirm { "confirm" } else { "auto" };
    let effects = [
        Reach::Change,
        Reach::Network,
        Reach::Folders,
        Reach::Web,
        Reach::Deliver,
        Reach::Publish,
        Reach::Outside,
    ];
    let words = effects.map(|reach| format!("{} {}", reach.name(), standings.word(reach, confirm)));
    format!("{mode} · {}", words.join(" · "))
}

/// The rows of `/status`.
pub fn status(scene: &Scene, stands: &Stands) -> (&'static str, Vec<Fact>) {
    let mut facts = vec![fact("signed in", stands.signed_in.as_str())];
    if let Some(model) = &stands.model {
        let effort = (model.effort.iter()).map(|word| format!("effort {word}"));
        let window = (stands.known.window).map(|size| format!("{} window", tokens(size)));
        let parts: Vec<String> = (std::iter::once(model.id.clone()))
            .chain(effort)
            .chain(window)
            .collect();
        facts.push(fact("model", parts.join(" · ")));
    }
    let mut session = vec![
        stands.session.clone(),
        if stands.resumed { "resumed" } else { "new" }.to_owned(),
        plural(scene.prompts.len(), "prompt"),
    ];
    if scene.uncertain() > 0 {
        session.push(plural(scene.uncertain(), "uncertain call"));
    }
    facts.push(fact("session", session.join(" · ")));
    let step = (stands.step).map_or_else(String::new, |(at, of)| format!(" · step {at} of {of}"));
    facts.push(fact(
        "run",
        format!("{}{step} · KB {}", stands.run, stands.kb),
    ));
    let policy = match &stands.pin {
        Some(pin) => format!(
            "pinned at {pin} · {} · {}",
            plural(stands.rules, "guard rule"),
            plural(stands.modes, "delivery mode")
        ),
        None => "none configured".to_owned(),
    };
    facts.push(fact("policy", policy));
    let mut sandbox = stands.sandbox.clone();
    if stands.roots > 0 {
        let roots = plural(stands.roots, "tool root");
        sandbox = format!("{sandbox} · {roots} accepted");
    }
    facts.push(fact("sandbox", sandbox));
    if !stands.files.is_empty() {
        facts.push(fact("instructions", stands.files.join(" · ")));
    }
    let effects = effects(&stands.standings, scene.confirm);
    facts.push(fact("standing", effects));
    for fact in &mut facts {
        fact.text = crate::decide::escape(&fact.text);
    }
    ("status", facts)
}
