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
    pub used: ModelChoice,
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
    let effort = match &models.used.effort {
        Some(word) if used => format!(" · effort {word}"),
        _ => String::new(),
    };
    let next = if model.efforts.is_empty() { "" } else { " " };
    Row {
        id: format!("{WORD}{}{next}", model.id),
        label: model.id.clone(),
        middle: format!("{window}{effort}"),
        right: if used { "in use" } else { "" }.to_owned(),
        off: None,
    }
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
