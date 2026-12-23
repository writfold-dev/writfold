//! The model cell of a row (#1130): what differs from the main agent's model,
//! and how it gives way where the row is narrow.
use crate::{layout::Room, scene::Scene};
use writfold_harness::{event::ModelChoice, id::AgentId};

/// The most cells the model column takes.
pub(crate) const MOST: usize = 26;
/// The cells an id's cut stops at, before the column shows providers.
pub(crate) const LEAST: usize = 12;
/// The fewest letters of an id that keep the effort beside it.
const KEPT: usize = 3;

/// A model ready to be drawn in its column.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Named {
    /// `kimi`, of `kimi/k3.2-flash`; empty where the id names none.
    provider: String,
    id: String,
    effort: Option<String>,
    /// The provider is not the main agent's.
    elsewhere: bool,
}

fn provider(choice: &ModelChoice) -> &str {
    choice
        .id
        .split_once('/')
        .map_or("", |(provider, _)| provider)
}

fn cells(text: &str, room: Room) -> usize {
    text.chars().map(room.measure).sum()
}

/// The first of `text` that `width` cells hold.
fn head(text: &str, width: usize, room: Room) -> String {
    let mut left = width;
    (text.chars())
        .take_while(|letter| {
            let fits = (room.measure)(*letter) <= left;
            left = left.saturating_sub((room.measure)(*letter));
            fits
        })
        .collect()
}

impl Named {
    /// `agent`'s model, when it is a child's and not the main agent's model
    /// and effort.
    pub(crate) fn of(scene: &Scene, agent: AgentId) -> Option<Self> {
        let choice = scene.other_model(agent)?;
        let main = scene.main_model()?;
        Some(Named::beside(choice, provider(main)))
    }

    /// `agent`'s cell in the table of `/usage`, which is a record: main's row
    /// names the model of its last request, and a child's is empty only on
    /// that model and effort.
    pub(crate) fn recorded(scene: &Scene, agent: AgentId) -> Option<Self> {
        let main = scene.main_ran();
        let choice = match agent {
            AgentId::MAIN => main,
            _ => scene.model_of(agent).filter(|choice| Some(*choice) != main),
        }?;
        Some(Named::beside(choice, main.map_or("", provider)))
    }

    /// `choice`, in a list whose main agent is on `main`'s provider.
    fn beside(choice: &ModelChoice, main: &str) -> Self {
        let own = provider(choice);
        let id = (choice.id.split_once('/')).map_or(choice.id.as_str(), |(_, id)| id);
        Named {
            provider: crate::decide::escape(own),
            id: crate::decide::escape(id),
            effort: choice.effort.as_deref().map(crate::decide::escape),
            elsewhere: own != main,
        }
    }

    /// The provider alone: nothing for one on the main agent's.
    pub(crate) fn elsewhere(&self) -> String {
        match self.elsewhere {
            true => self.provider.clone(),
            false => String::new(),
        }
    }

    /// `openai/gpt-6.3…·high` in at most `width` cells: the end of the id is
    /// cut first, and the effort goes only when fewer than three letters of
    /// the id would be left.
    pub(crate) fn cut(&self, width: usize, room: Room) -> String {
        let prefix = match self.provider.is_empty() {
            true => String::new(),
            false => format!("{}/", self.provider),
        };
        let mut effort = (self.effort.as_ref()).map_or_else(String::new, |one| format!("·{one}"));
        let whole = format!("{prefix}{}{effort}", self.id);
        if cells(&whole, room) <= width {
            return whole;
        }
        let over = |effort: &str| {
            (cells(&prefix, room).saturating_add(cells(effort, room)))
                .saturating_add(cells("…", room))
        };
        if width.saturating_sub(over(&effort)) < KEPT {
            effort = String::new();
        }
        let id = head(&self.id, width.saturating_sub(over(&effort)), room);
        head(&format!("{prefix}{id}…{effort}"), width, room)
    }
}
