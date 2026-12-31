//! Which model, and at what effort, a child runs on (#975,
//! `docs/rfcs/2026-12-22-child-models.md`). The host tells the engine the
//! session's choice, the operator's `[model] children` list, a project's and
//! the efforts each model takes (`Event::Children`, journaled, so a resumed
//! session chooses the same). `native::model` decides; this file gives the
//! names their numbers and words the answer.
use crate::event::ModelChoice;
pub use writfold_core::native::model::Source;
use writfold_core::native::model::{
    self, Chosen, Effort, Efforts, Request, Row, Sent, Session, Stated, Unallowed,
};

#[cfg(test)]
mod tests;

/// One model of a list, as a file names it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Listed {
    pub id: String,
    /// The only efforts a child may ask of it; `None` caps nothing.
    pub efforts: Option<Vec<String>>,
    /// The operator's one line about it, shown to the model.
    pub note: Option<String>,
}

/// The efforts one model is known to take.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Takes {
    pub id: String,
    pub efforts: Vec<String>,
}

/// What the host knows that the choice needs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Told {
    /// The session's choice as it started. `/model` replaces it.
    pub session: ModelChoice,
    /// The operator's `[model] children`.
    pub operator: Vec<Listed>,
    /// A project's, which can only remove.
    pub project: Option<Vec<Listed>>,
    /// Refuse a profile whose model is not allowed, instead of running it
    /// on the session's.
    pub strict: bool,
    /// The models whose efforts are known. Any other may be asked any.
    pub takes: Vec<Takes>,
    /// The providers' ids (#1119): a name is `provider/id` among them. A
    /// journal from before has none, and its names are left as they are.
    pub providers: Vec<String>,
    /// Optional `(id, display_name)` table so approval boxes name providers
    /// without hardcoding any provider name in the engine or view (#1125).
    pub provider_names: Vec<(String, String)>,
}

/// What a `spawn` call or a profile names.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Ask<'a> {
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
}

/// What a child runs on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Picked {
    /// The model in full, as its requests name it.
    pub choice: ModelChoice,
    /// The model as screens and the agent read it.
    pub shown: String,
    pub source: Source,
    /// What the profile asked for and was not given, said in the result.
    pub dropped: Vec<String>,
}

impl Picked {
    /// The spawn result's words for what runs.
    pub fn line(&self) -> String {
        let source = match self.source {
            Source::Spawn => "spawn",
            Source::Profile => "profile",
            Source::Session => "session",
        };
        let effort = self.choice.effort.as_deref().unwrap_or("default");
        let mut line = format!("model={} effort={effort} source={source}", self.shown);
        for said in &self.dropped {
            line.push('\n');
            line.push_str(said);
        }
        line
    }
}

const WORDS: [(&str, Effort); 7] = [
    ("none", Effort::Off),
    ("minimal", Effort::Minimal),
    ("low", Effort::Low),
    ("medium", Effort::Medium),
    ("high", Effort::High),
    ("xhigh", Effort::Xhigh),
    ("max", Effort::Max),
];

/// The seven words a provider may name an effort with, in their order.
pub fn effort_names() -> [&'static str; 7] {
    WORDS.map(|(name, _)| name)
}

fn stated(word: &str) -> Stated {
    let found = WORDS.iter().find(|(name, _)| *name == word);
    found.map_or(Stated::Other, |(_, effort)| Stated::Word(*effort))
}

fn word(effort: Effort) -> &'static str {
    match effort {
        Effort::Off => "none",
        Effort::Minimal => "minimal",
        Effort::Low => "low",
        Effort::Medium => "medium",
        Effort::High => "high",
        Effort::Xhigh => "xhigh",
        Effort::Max => "max",
    }
}

/// Exactly these words, and whether a request may state none.
fn set_of(words: &[String], unset: bool) -> Efforts {
    let has = |name: &str| words.iter().any(|one| one == name);
    Efforts {
        unset,
        off: has("none"),
        minimal: has("minimal"),
        low: has("low"),
        medium: has("medium"),
        high: has("high"),
        xhigh: has("xhigh"),
        max: has("max"),
    }
}

/// Model names as the numbers the kernel compares.
#[derive(Default)]
struct Names(Vec<String>);

impl Names {
    fn number(&mut self, name: &str) -> u64 {
        let at = self.0.iter().position(|one| one == name);
        let at = at.unwrap_or_else(|| {
            self.0.push(name.to_owned());
            self.0.len().saturating_sub(1)
        });
        u64::try_from(at).unwrap_or(u64::MAX)
    }

    fn name(&self, number: u64) -> &str {
        let at = usize::try_from(number).ok();
        at.and_then(|at| self.0.get(at)).map_or("", String::as_str)
    }
}

impl Told {
    /// The provider of the session's choice; one from before has none of its
    /// own and is the first.
    pub fn provider(&self, session: &ModelChoice) -> String {
        let first = self.providers.first().map_or("", String::as_str);
        crate::names::read(&session.id, &self.providers, first).0
    }

    /// The provider of `name`, while `session` is the session's choice.
    pub fn provider_of(&self, session: &ModelChoice, name: &str) -> String {
        crate::names::read(name, &self.providers, &self.provider(session)).0
    }

    /// Display name for a provider id, falling back to the id itself.
    pub fn provider_display(&self, id: &str) -> String {
        self.provider_names
            .iter()
            .find(|(pid, _)| pid.eq_ignore_ascii_case(id))
            .map_or_else(|| id.to_owned(), |(_, name)| name.clone())
    }

    /// `name` in full, while `session` is the session's choice.
    pub fn full(&self, session: &ModelChoice, name: &str) -> String {
        crate::names::full(name, &self.providers, &self.provider(session))
    }

    /// `name` as screens and the agent read it.
    pub fn shown(&self, session: &ModelChoice, name: &str) -> String {
        crate::names::short(name, &self.providers, &self.provider(session))
    }

    /// What `id`, in full, takes by itself.
    fn takes(&self, session: &ModelChoice, id: &str) -> Efforts {
        let known = self
            .takes
            .iter()
            .find(|one| self.full(session, &one.id) == id);
        match known {
            Some(known) => set_of(&known.efforts, true),
            None => set_of(&WORDS.map(|(name, _)| name.to_owned()), true),
        }
    }

    /// A file's row: what the model takes, cut to the file's list.
    fn row(&self, session: &ModelChoice, listed: &Listed, names: &mut Names) -> Row {
        let id = self.full(session, &listed.id);
        let takes = self.takes(session, &id);
        let efforts = match &listed.efforts {
            Some(words) => model::both(takes, set_of(words, false)),
            None => takes,
        };
        Row {
            model: names.number(&id),
            efforts,
        }
    }

    /// The session, and the operator's list as the project's left it.
    fn allowed(&self, session: &ModelChoice, names: &mut Names) -> (Session, Vec<Row>) {
        let id = self.full(session, &session.id);
        let mine = Session {
            model: names.number(&id),
            effort: session.effort.as_deref().map_or(Stated::Unset, stated),
            takes: self.takes(session, &id),
        };
        let mut row = |l: &Listed| self.row(session, l, names);
        let operator: Vec<Row> = self.operator.iter().map(&mut row).collect();
        let project: Option<Vec<Row>> =
            (self.project.as_ref()).map(|list| list.iter().map(&mut row).collect());
        let allowed = model::narrow(&operator, project.as_deref(), mine.model);
        (mine, allowed)
    }

    /// What a child runs on while the session is on `session`, or the words
    /// of the refusal.
    pub fn pick(
        &self,
        session: &ModelChoice,
        spawn: Ask<'_>,
        profile: Ask<'_>,
    ) -> Result<Picked, String> {
        let mut names = Names::default();
        let (mine, allowed) = self.allowed(session, &mut names);
        let request = |ask: Ask<'_>, names: &mut Names| Request {
            model: ask
                .model
                .map(|name| names.number(&self.full(session, name))),
            effort: ask.effort.map(stated),
        };
        let asked = request(spawn, &mut names);
        let declared = request(profile, &mut names);
        match model::choose(asked, declared, mine, &allowed, self.strict) {
            Chosen::Use {
                model,
                effort,
                source,
                dropped_model,
                dropped_effort,
            } => {
                let id = names.name(model).to_owned();
                let shown = self.shown(session, &id);
                let effort = match effort {
                    Sent::Session => session.effort.clone(),
                    Sent::Unset => None,
                    Sent::Word(effort) => Some(word(effort).to_owned()),
                };
                let mut dropped = Vec::new();
                if let Some(named) = profile.model.filter(|_| dropped_model) {
                    dropped.push(format!(
                        "profile asked for {named}, which you do not allow for children; running on {shown}"
                    ));
                }
                if let Some(named) = profile.effort.filter(|_| dropped_effort) {
                    let now = effort.as_deref().unwrap_or("default");
                    dropped.push(format!(
                        "profile asked for the effort {named}, which {shown} is not allowed here; running at {now}"
                    ));
                }
                Ok(Picked {
                    choice: ModelChoice { id, effort },
                    shown,
                    source,
                    dropped,
                })
            }
            Chosen::Refused {
                why,
                session: own,
                others,
            } => {
                let shown = self.shown(session, &session.id);
                let what = what(why, spawn, profile, &shown);
                let mine = self.takes(session, &self.full(session, &session.id));
                let mut list = vec![format!("{shown} (the session's)")];
                if let Some(words) = capped(mine, own) {
                    list = vec![format!("{shown} (the session's: {words})")];
                }
                list.extend(others.iter().map(|row| {
                    let id = self.shown(session, names.name(row.model));
                    format!("{id} ({})", words(row.efforts))
                }));
                let asked = spawn.model.or(profile.model);
                let near = asked.and_then(|name| crate::names::near(name, &self.providers));
                let meant = near.map_or_else(String::new, |(provider, id)| {
                    format!("\n  there is no provider of that name: did you mean {provider}/{id}?")
                });
                Err(format!(
                    "✗ refused at subagent-start: {what}{meant}\n  allowed: {}\n  next: spawn again with one of these, or with no model to use the session's",
                    list.join(", ")
                ))
            }
        }
    }

    /// The models a child may name besides the session's, each with its
    /// efforts and the operator's note.
    pub fn offered(&self, session: &ModelChoice) -> Vec<(String, String, Option<String>)> {
        let mut names = Names::default();
        let (mine, allowed) = self.allowed(session, &mut names);
        let rows = model::others(mine, &allowed);
        rows.iter()
            .map(|row| {
                let id = names.name(row.model).to_owned();
                let mut lists = self.operator.iter();
                let listed = lists.find(|one| self.full(session, &one.id) == id);
                let note = listed.and_then(|one| one.note.clone());
                (self.shown(session, &id), words(row.efforts), note)
            })
            .collect()
    }
}

/// The most models the row for the model names.
const MOST: usize = 20;

impl Told {
    /// The row the model reads of the models it may name for a child; none
    /// when there is nothing to choose.
    pub fn briefing(&self) -> Option<String> {
        let offered = self.offered(&self.session);
        if offered.is_empty() {
            return None;
        }
        let session_prov = self.provider(&self.session);
        let multi_provider = offered
            .iter()
            .any(|(id, _, _)| self.provider_of(&self.session, id) != session_prov);
        let session_label = if multi_provider {
            self.full(&self.session, &self.session.id)
        } else {
            self.shown(&self.session, &self.session.id)
        };
        let mut rows = vec![format!(
            "== MODELS A CHILD MAY RUN ON (`spawn` with `model` and `effort`; omit both for yours, {session_label}) =="
        )];
        rows.extend(offered.iter().take(MOST).map(|(id, efforts, note)| {
            let shown_id = if multi_provider {
                self.full(&self.session, id)
            } else {
                id.clone()
            };
            let note = note.as_ref().map(|note| format!(": {note}"));
            let effort_text = if efforts.is_empty() {
                "no effort".to_owned()
            } else {
                format!("efforts {efforts}")
            };
            format!("- {shown_id} ({effort_text}){}", note.unwrap_or_default())
        }));
        let more = offered.len().saturating_sub(MOST);
        if more > 0 {
            rows.push(format!("- and {more} more"));
        }
        rows.push("== END ==".to_owned());
        Some(rows.join("\n"))
    }
}

/// What a refusal is about, in words.
fn what(why: Unallowed, spawn: Ask<'_>, profile: Ask<'_>, session: &str) -> String {
    let named = spawn.model.or(profile.model).unwrap_or(session);
    let effort = spawn.effort.or(profile.effort).unwrap_or("");
    match why {
        Unallowed::SpawnModel => {
            format!("the model {named} is not one you may give a child here")
        }
        Unallowed::ProfileModel => {
            format!("the profile's model {named} is not one a child may have here")
        }
        Unallowed::SpawnEffort => {
            format!("the effort {effort} is not one you may give {named} here")
        }
        Unallowed::ProfileEffort => {
            format!("the profile's effort {effort} is not one {named} may have here")
        }
    }
}

/// The words `set` names.
fn words(set: Efforts) -> String {
    let named: Vec<&str> = WORDS
        .iter()
        .filter(|(_, effort)| model::takes(set, Stated::Word(*effort)))
        .map(|(name, _)| *name)
        .collect();
    named.join(", ")
}

/// The session's efforts, when the list caps them.
fn capped(takes: Efforts, own: Efforts) -> Option<String> {
    (own != takes).then(|| words(own))
}
