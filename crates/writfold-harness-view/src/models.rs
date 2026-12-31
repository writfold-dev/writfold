//! The rows of `/model` (#848, #1124): the models each signed-in provider
//! offers, grouped by provider with what is left and an inline effort picker,
//! plus unsigned providers at the end (`Enter` opens `/login`).
pub mod grouped;

use crate::{
    list::Row,
    rank::{self, Source},
};
use writfold_harness::event::ModelChoice;

/// The efforts of a model, as far as they are known.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Efforts {
    /// Nothing is known of the model.
    Unknown,
    /// Exactly these, in order; empty: the model takes none.
    Takes(&'static [&'static str]),
}

// Written out: the quality gate reads no `#[default]` attribute.
impl Efforts {
    const UNTOLD: Efforts = Efforts::Unknown;
}

impl Default for Efforts {
    fn default() -> Self {
        Efforts::UNTOLD
    }
}

impl Efforts {
    /// The words known to be taken; none for a model that is not known.
    pub fn words(self) -> &'static [&'static str] {
        match self {
            Efforts::Unknown => &[],
            Efforts::Takes(words) => words,
        }
    }
}

/// The effort a model takes when none is sent, as the provider said it
/// (#1573).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Own {
    pub word: String,
    /// The plan's list of models said it; else a response reported it.
    pub listed: bool,
}

/// What is known of a model.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Known {
    pub id: String,
    /// Provider id in multi-provider grouped mode (empty in flat mode).
    pub provider: String,
    /// The tokens its context window holds.
    pub window: Option<u64>,
    /// The efforts it takes.
    pub efforts: Efforts,
    /// Whether this model takes images (`Takes::Unstated` when not declared).
    pub images: writfold_harness::tool::picture::Takes,
    /// Stated token ceiling for one picture; `None` defaults to 4,096 when `images == Takes::Yes`.
    pub image_tokens: Option<u64>,
    /// Whether this model calls tools.
    pub tools: bool,
    /// Whether this model reports cached input.
    pub cache: bool,
    /// Optional operator note about this model.
    pub note: Option<String>,
}

impl Default for Known {
    fn default() -> Self {
        Known {
            id: String::new(),
            provider: String::new(),
            window: None,
            efforts: Efforts::Unknown,
            images: writfold_harness::tool::picture::Takes::Unstated,
            image_tokens: None,
            tools: false,
            cache: false,
            note: None,
        }
    }
}

/// One provider group in the `/model` list (#1124). The view knows no
/// provider by name; the host fills this from its table.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProviderGroup {
    pub id: String,
    pub name: String,
    pub signed_in: bool,
    pub sign_in: String,
    /// Tightest remaining window (e.g. `weekly 38% left`), or `None` for `left: not stated`.
    pub left: Option<String>,
}

/// The models as read when the list opened, and the one in use.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Models {
    /// Where the rows are from, or why they could not be read.
    pub header: String,
    pub all: Vec<Known>,
    /// Provider groups (#1124); empty keeps the flat single-provider list.
    pub groups: Vec<ProviderGroup>,
    /// Whether `all` is everything this sign-in offers, so that a name
    /// outside it is wrong: a plan's catalogue that was read.
    pub whole: bool,
    pub used: ModelChoice,
    /// The models the operator's `[model] children` allows subagents, and
    /// those of them a project's list removes (#1010).
    pub allowed: Vec<String>,
    pub removed: Vec<String>,
    /// The effort a model starts on, for each that does not start on its
    /// own (#1382).
    pub starts: std::collections::BTreeMap<String, String>,
    /// The effort each model takes of itself, where the provider said it.
    pub own: std::collections::BTreeMap<String, Own>,
}

/// The command word and the space the list of models follows.
pub const WORD: &str = "/model ";

/// `1050000` as `1.05M`, `128000` as `128k`: cut, never rounded up.
pub(crate) fn tokens(count: u64) -> String {
    if count >= 1_000_000 {
        let (whole, rest) = (count.div_euclid(1_000_000), count.rem_euclid(1_000_000));
        let cents = format!("{:02}", rest.div_euclid(10_000));
        let cents = cents.trim_end_matches('0');
        let point = if cents.is_empty() { "" } else { "." };
        return format!("{whole}{point}{cents}M");
    }
    format!("{}k", count.div_euclid(1_000))
}

/// Why `choice` is not set unless the operator insists: a name the whole
/// list lacks, or an effort `known`, the model's, does not take.
pub fn refusal(models: &Models, known: &Known, choice: &ModelChoice) -> Option<String> {
    let id = &choice.id;
    if models.whole
        && !models
            .all
            .iter()
            .any(|model| model.id == *id || grouped::full_id(model) == *id)
    {
        let listed: Vec<&str> = models.all.iter().map(|model| model.id.as_str()).collect();
        let listed = listed.join(", ");
        return Some(format!(
            "your plan does not list {id} · it lists {listed} · not set; \
             /model {id} --force uses it anyway"
        ));
    }
    let word = choice.effort.as_deref()?;
    // A model that is not known may be sent any word a provider names.
    let every = writfold_harness::children::effort_names();
    let takes: &[&str] = match known.efforts {
        Efforts::Unknown => &every,
        Efforts::Takes(words) => words,
    };
    if takes.contains(&word) {
        return None;
    }
    if takes.is_empty() {
        return Some(format!(
            "{id} takes no effort · not set; /model {id} {word} --force sends it anyway"
        ));
    }
    let takes = takes.join(", ");
    Some(format!(
        "{id} does not take the effort {word} · it takes {takes} · not set; \
         /model {id} {word} --force sends it anyway"
    ))
}

/// The rows for what is typed after the command word, and their header.
pub fn rows(models: &Models, typed: &str) -> Option<(String, Vec<Row>)> {
    let rest = typed.strip_prefix(WORD)?;
    // After an id comes its effort, which is the slider's.
    if rest.contains(' ') {
        return None;
    }
    if !models.groups.is_empty() {
        return Some((models.header.clone(), grouped::rows(models, rest)));
    }
    let items =
        (models.all.iter().enumerate()).map(|(order, model)| ([model.id.as_str()], order, model));
    let (named, _) = rank::rank_fields(items, rest, Source::Models);
    let rows = named
        .into_iter()
        .map(|model| row(models, model, rest))
        .collect();
    Some((models.header.clone(), rows))
}

fn row(models: &Models, model: &Known, letters: &str) -> Row {
    let used = model.id == models.used.id;
    let window = model.window.map_or_else(
        || "window not known".to_owned(),
        |window| format!("{} window", tokens(window)),
    );
    let takes = match model.efforts {
        Efforts::Unknown => String::new(),
        Efforts::Takes([]) => " · no effort".to_owned(),
        Efforts::Takes([only]) => format!(" · {only}"),
        Efforts::Takes([first, .., last]) => format!(" · {first} to {last}"),
    };
    let set = match &models.used.effort {
        Some(word) if used => format!(" · now {word}"),
        None if used => " · now default".to_owned(),
        _ => String::new(),
    };
    let next = match model.efforts.words() {
        [] => "",
        _ => " ",
    };
    Row {
        id: format!("{WORD}{}{next}", model.id),
        label: model.id.clone(),
        marks: rank::marks(&model.id, letters),
        middle: format!("{window}{takes}{set}"),
        right: mark(models, &model.id).to_owned(),
        off: None,
    }
}

/// What the right column says of a model. The session's own is always
/// allowed to subagents, so it says only that it is in use.
fn mark(models: &Models, id: &str) -> &'static str {
    let in_list = |list: &[String]| list.iter().any(|one| one == id);
    if id == models.used.id {
        "in use"
    } else if in_list(&models.removed) {
        "removed by the project"
    } else if in_list(&models.allowed) {
        "subagents"
    } else {
        ""
    }
}

/// The line under the list while subagents have only the session's model.
pub fn hint(models: &Models) -> Option<&'static str> {
    let none = models.allowed.iter().all(|id| models.removed.contains(id));
    none.then_some("subagents use the session's model · ctrl+s allows another for them")
}

#[cfg(test)]
mod tests;
