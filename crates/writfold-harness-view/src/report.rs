//! `/status` (#850): one row per fact, from the scene and from what the
//! host holds. `/usage` is a screen of its own ([`crate::usage`]).
//!
//! A fact that is not known is left out, and no number here is an estimate.
//!
//! Narrow: a row that does not fit says its short form, then an agent's
//! name is cut, then the text wraps by word under itself. A number is never
//! cut.
use crate::{
    layout::{self, Look, Room},
    line::{Line, Tone},
    models::{Known, tokens},
    scene::{Block, Fact, Scene},
};
use writfold_harness::event::Mode;
use writfold_harness::id::AgentId;
use writfold_harness::{
    event::ModelChoice,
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
        let mut look = Look::new(&label, &rest, Tone::Dim, Tone::Dim);
        look.chrome = 2;
        layout::rows(out, look, text, room);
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

/// What `/status` needs beyond the scene.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Stands {
    pub signed_in: String,
    pub model: Option<ModelChoice>,
    /// Where the effort is from, when it is not the model's own (#1382).
    pub effort_from: Option<String>,
    /// What a turn may spend and who says so (#1581).
    pub turn: String,
    /// The model's own effort, where the provider said it (#1573).
    pub own: Option<crate::models::Own>,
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
    /// The folders under home shown to commands (#1062).
    pub shown: Vec<String>,
    pub files: Vec<String>,
    pub standings: Standings,
    /// The models a child may name besides the session's, each with its
    /// efforts (#976).
    pub children: Vec<String>,
    /// What holds the session, one line each (#1555).
    pub held: Vec<String>,
}

/// The standing of each effect in this mode.
fn effects(standings: &Standings, mode: Mode) -> String {
    let effects = [
        Reach::Change,
        Reach::Network,
        Reach::Folders,
        Reach::Web,
        Reach::Deliver,
        Reach::Publish,
        Reach::Outside,
    ];
    let words = effects.map(|reach| format!("{} {}", reach.name(), standings.word(reach, mode)));
    let report = standings.report_word();
    let name = crate::scene::mode::word(mode);
    format!("{name} · {} · report {report}", words.join(" · "))
}

/// One row for each uncertain call (#972) and each thing that holds the
/// session, and the one word that answers them.
fn unsure(scene: &Scene, held: &[String]) -> Vec<Fact> {
    let calls = scene.unsure().iter().map(|one| {
        let when = if one.earlier {
            " · from an earlier sitting"
        } else {
            ""
        };
        fact("uncertain", format!("#{} {}{when}", one.call.0, one.head))
    });
    let holds = held.iter().map(|what| fact("holds", what.as_str()));
    let way = (scene.uncertain() > 0 || !held.is_empty()).then(|| {
        let says = "look at what may have changed, then /settle answers them, one at a time";
        fact("", says)
    });
    calls.chain(holds).chain(way).collect()
}

/// The requests raised, counted by what each asked for.
fn asked(scene: &Scene) -> Option<Fact> {
    let mut reaches: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for reach in (scene.asked.values()).flat_map(|rung| rung.split(" and ")) {
        let count = reaches.entry(reach).or_default();
        *count = count.saturating_add(1);
    }
    let counts = reaches.iter().map(|(reach, n)| format!("{reach} {n}"));
    let all: Vec<String> = std::iter::once(plural(scene.asked.len(), "request"))
        .chain(counts)
        .collect();
    (!scene.asked.is_empty()).then(|| fact("asked", all.join(" · ")))
}

/// The step each agent that owes one has next, as its refusal's `next:`
/// line has it; an agent but the root is named.
fn owes(scene: &Scene) -> impl Iterator<Item = Fact> + '_ {
    scene
        .owing()
        .map(|(agent, step)| match agent == AgentId::MAIN {
            true => fact("owes", step),
            false => fact("owes", format!("{}: {step}", scene.name(agent))),
        })
}

/// The effort of the model in use and where it is from.
fn effort(sent: Option<&str>, stands: &Stands) -> String {
    match (sent, &stands.effort_from, &stands.own) {
        (Some(word), Some(from), _) => format!("effort {word} ({from})"),
        (Some(word), None, _) => format!("effort {word}"),
        (None, _, Some(own)) => {
            let said = match own.listed {
                true => "from the plan's list",
                false => "as a response reported",
            };
            format!("effort {} (the model's own, {said})", own.word)
        }
        (None, _, None) => {
            "effort default (the model's own; the provider has not said which)".to_owned()
        }
    }
}

/// The rows of `/status`.
pub fn status(scene: &Scene, stands: &Stands) -> (&'static str, Vec<Fact>) {
    let mut facts = vec![fact("signed in", stands.signed_in.as_str())];
    if let Some(model) = &stands.model {
        let effort = effort(model.effort.as_deref(), stands);
        let window = (stands.known.window).map(|size| format!("{} window", tokens(size)));
        let parts: Vec<String> = (std::iter::once(model.id.clone()))
            .chain(std::iter::once(effort))
            .chain(window)
            .collect();
        facts.push(fact("model", parts.join(" · ")));
    }
    if !stands.turn.is_empty() {
        facts.push(fact("turn", stands.turn.as_str()));
    }
    if !stands.children.is_empty() {
        facts.push(fact("children may use", stands.children.join(" · ")));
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
    facts.extend(owes(scene));
    facts.extend(unsure(scene, &stands.held));
    facts.extend(asked(scene));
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
    if !stands.shown.is_empty() {
        let undo = "to take one back, delete its line in ~/.config/writfold/added-tool-roots";
        let shown = format!("{} · {undo}", stands.shown.join(" · "));
        facts.push(fact("read-only", shown));
    }
    if !stands.files.is_empty() {
        facts.push(fact("instructions", stands.files.join(" · ")));
    }
    let effects = effects(&stands.standings, scene.mode_in_force());
    facts.push(fact("standing", effects));
    if !scene.work.is_empty() {
        let folders = scene.work.join(" · ");
        facts.push(fact("work folders", format!("{folders} · /work")));
    }
    let held: Vec<String> = (scene.approvals.iter())
        .filter(|held| !held.once)
        .map(|held| format!("{}  {}: {}", held.id, held.reach, held.words))
        .collect();
    if !held.is_empty() {
        let held = held.join(" · ");
        facts.push(fact("approved", format!("{held} · /forget N drops one")));
    }
    for fact in &mut facts {
        fact.text = crate::decide::escape(&fact.text);
    }
    ("status", facts)
}
