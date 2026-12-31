//! Serializable mirrors for [`Opening`], [`Fields`], [`Found`], and
//! [`KeyCode`] used by `WRITFOLD_RECORD` (#1797).
use crossterm::event::KeyCode;
use serde::{Deserialize, Serialize};
#[cfg(test)]
use writfold_harness_view::status::{News, Pay, Place};
use writfold_harness_view::{paths::Found, scene::Opening, status::Fields};

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RecOpening {
    pub version: String,
    pub model: String,
    pub plan: bool,
    pub signed_out: bool,
    pub folder: String,
    pub branch: Option<String>,
    pub resumed: Option<String>,
    pub left: Option<String>,
    pub hints: bool,
}

impl RecOpening {
    pub fn from_opening(o: &Opening) -> Self {
        RecOpening {
            version: o.version.clone(),
            model: o.model.clone(),
            plan: o.plan,
            signed_out: o.signed_out,
            folder: o.folder.clone(),
            branch: o.branch.clone(),
            resumed: o.resumed.clone(),
            left: o.left.clone(),
            hints: o.hints,
        }
    }

    #[cfg(test)]
    pub fn into_opening(self) -> Opening {
        Opening {
            version: self.version,
            model: self.model,
            plan: self.plan,
            signed_out: self.signed_out,
            folder: self.folder,
            branch: self.branch,
            not_repo: false,
            no_kb: false,
            kb_line: None,
            resumed: self.resumed,
            left: self.left,
            hints: self.hints,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RecFields {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub folder: Option<String>,
    pub home: bool,
    pub branch: Option<String>,
    pub plan: bool,
}

impl RecFields {
    pub fn from_fields(f: &Fields) -> Self {
        RecFields {
            model: f.model.clone(),
            effort: f.effort.clone(),
            folder: f.place.folder.clone(),
            home: f.place.home,
            branch: f.place.branch.clone(),
            plan: f.news.pay == Some(writfold_harness_view::status::Pay::Plan),
        }
    }

    #[cfg(test)]
    pub fn into_fields(self) -> Fields {
        Fields {
            model: self.model,
            effort: self.effort,
            news: News {
                pay: self.plan.then_some(Pay::Plan),
                ..News::default()
            },
            place: Place {
                folder: self.folder,
                home: self.home,
                branch: self.branch,
                ..Place::default()
            },
            ..Fields::default()
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RecFound {
    pub letters: String,
    pub folder: String,
    pub paths: Vec<String>,
    pub all: usize,
    pub listing: bool,
}

impl RecFound {
    pub fn from_found(f: &Found) -> Self {
        RecFound {
            letters: f.letters.clone(),
            folder: f.folder.clone(),
            paths: f.paths.clone(),
            all: f.all,
            listing: f.listing,
        }
    }

    #[cfg(test)]
    pub fn into_found(self) -> Found {
        Found {
            letters: self.letters,
            folder: self.folder,
            paths: self.paths,
            all: self.all,
            listing: self.listing,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum RecKeyCode {
    Char { c: char },
    Enter,
    Esc,
    Backspace,
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Other,
}

impl RecKeyCode {
    pub fn from_code(code: KeyCode) -> Self {
        match code {
            KeyCode::Char(c) => RecKeyCode::Char { c },
            KeyCode::Enter => RecKeyCode::Enter,
            KeyCode::Esc => RecKeyCode::Esc,
            KeyCode::Backspace => RecKeyCode::Backspace,
            KeyCode::Tab => RecKeyCode::Tab,
            KeyCode::BackTab => RecKeyCode::BackTab,
            KeyCode::Up => RecKeyCode::Up,
            KeyCode::Down => RecKeyCode::Down,
            KeyCode::Left => RecKeyCode::Left,
            KeyCode::Right => RecKeyCode::Right,
            KeyCode::Home => RecKeyCode::Home,
            KeyCode::End => RecKeyCode::End,
            KeyCode::PageUp => RecKeyCode::PageUp,
            KeyCode::PageDown => RecKeyCode::PageDown,
            KeyCode::Delete => RecKeyCode::Delete,
            _ => RecKeyCode::Other,
        }
    }

    #[cfg(test)]
    pub fn to_code(&self) -> Option<KeyCode> {
        Some(match self {
            RecKeyCode::Char { c } => KeyCode::Char(*c),
            RecKeyCode::Enter => KeyCode::Enter,
            RecKeyCode::Esc => KeyCode::Esc,
            RecKeyCode::Backspace => KeyCode::Backspace,
            RecKeyCode::Tab => KeyCode::Tab,
            RecKeyCode::BackTab => KeyCode::BackTab,
            RecKeyCode::Up => KeyCode::Up,
            RecKeyCode::Down => KeyCode::Down,
            RecKeyCode::Left => KeyCode::Left,
            RecKeyCode::Right => KeyCode::Right,
            RecKeyCode::Home => KeyCode::Home,
            RecKeyCode::End => KeyCode::End,
            RecKeyCode::PageUp => KeyCode::PageUp,
            RecKeyCode::PageDown => KeyCode::PageDown,
            RecKeyCode::Delete => KeyCode::Delete,
            RecKeyCode::Other => return None,
        })
    }
}
