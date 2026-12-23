//! The rows of `/model` (#848): the models this sign-in can be asked for,
//! and the efforts of one. A row's identity is the line it runs; one that
//! ends in a space opens the next list.
use crate::list::Row;
use writfold_harness::event::ModelChoice;

/// What is known of a model.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Known {
    pub id: String,
    /// The tokens its context window holds.
    pub window: Option<u64>,
    /// The efforts it takes; empty when none is known.
    pub efforts: &'static [&'static str],
}

/// The models as read when the list opened, and the one in use.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Models {
    /// Where the rows are from, or why they could not be read.
    pub header: String,
    pub all: Vec<Known>,
    /// Whether `all` is everything this sign-in offers, so that a name
    /// outside it is wrong: a plan's catalogue that was read.
    pub whole: bool,
    pub used: ModelChoice,
    /// The models the operator's `[model] children` allows subagents, and
    /// those of them a project's list removes (#1010).
    pub allowed: Vec<String>,
    pub removed: Vec<String>,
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

/// Every effort a provider may name, for a model whose own are not known.
const EFFORTS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// Why `choice` is not set unless the operator insists: a name the whole
/// list lacks, or an effort `known`, the model's, does not take.
pub fn refusal(models: &Models, known: &Known, choice: &ModelChoice) -> Option<String> {
    let id = &choice.id;
    if models.whole && !models.all.iter().any(|model| model.id == *id) {
        let listed: Vec<&str> = models.all.iter().map(|model| model.id.as_str()).collect();
        let listed = listed.join(", ");
        return Some(format!(
            "your plan does not list {id} · it lists {listed} · not set; \
             /model {id} --force uses it anyway"
        ));
    }
    let word = choice.effort.as_deref()?;
    let takes: &[&str] = if known.efforts.is_empty() {
        &EFFORTS
    } else {
        known.efforts
    };
    if takes.contains(&word) {
        return None;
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
    if let Some((id, begun)) = rest.split_once(' ') {
        let model = models.all.iter().find(|model| model.id == id)?;
        let header = format!("effort of {id} · enter chooses · esc goes back");
        return Some((header, efforts(models, model, begun.trim_start())));
    }
    let named = models.all.iter().filter(|model| model.id.contains(rest));
    let rows = named.map(|model| row(models, model)).collect();
    Some((models.header.clone(), rows))
}

fn row(models: &Models, model: &Known) -> Row {
    let used = model.id == models.used.id;
    let window = model.window.map_or_else(
        || "window not known".to_owned(),
        |window| format!("{} window", tokens(window)),
    );
    let takes = match model.efforts {
        [] => String::new(),
        [only] => format!(" · {only}"),
        [first, .., last] => format!(" · {first} to {last}"),
    };
    let set = match &models.used.effort {
        Some(word) if used => format!(" · now {word}"),
        None if used => " · now default".to_owned(),
        _ => String::new(),
    };
    let next = if model.efforts.is_empty() { "" } else { " " };
    Row {
        id: format!("{WORD}{}{next}", model.id),
        label: model.id.clone(),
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

fn efforts(models: &Models, model: &Known, begun: &str) -> Vec<Row> {
    let used = |effort: Option<&str>| {
        models.used.id == model.id && models.used.effort.as_deref() == effort
    };
    let right = |effort| if used(effort) { "in use" } else { "" }.to_owned();
    let own = Row {
        id: format!("{WORD}{}", model.id),
        label: "default".to_owned(),
        middle: "the model's own; no effort is sent".to_owned(),
        right: right(None),
        off: None,
    };
    let words = model.efforts.iter().map(|word| Row {
        id: format!("{WORD}{} {word}", model.id),
        label: (*word).to_owned(),
        right: right(Some(word)),
        ..Row::default()
    });
    let all = std::iter::once(own).chain(words);
    all.filter(|row| row.label.starts_with(begun)).collect()
}

#[cfg(test)]
mod tests;
