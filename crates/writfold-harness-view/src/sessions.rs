//! The rows of `/resume` (#849): the earlier sessions of this work tree, as
//! their journals say. A session that cannot be opened is an off row with
//! the reason. A date is the journal's last write, never "2 h ago".
use crate::{
    list::Row,
    rank::{self, Source},
};

/// The command word and the space the list of sessions follows.
pub const WORD: &str = "/resume ";

/// The most of a first prompt a row holds, in characters.
const PROMPT: usize = 120;

/// One earlier session.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Session {
    pub id: String,
    /// When its journal was last written.
    pub when: String,
    pub prompts: usize,
    /// The first prompt; none when it is not known.
    pub first: Option<String>,
    /// How it ended: `settled`, `2 uncertain calls`.
    pub end: String,
    /// Why it cannot be opened.
    pub off: Option<String>,
    /// Only programs sat at it (#1072).
    pub program: bool,
    /// The version of the build that last wrote it (#1587), or that it is
    /// not recorded.
    pub version: String,
}

/// The mark of a session only programs had.
const PROGRAM: &str = "(by a program) ";

/// The sessions as read when the list opened.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Sessions {
    /// What Enter does, or why there is nothing to list.
    pub header: String,
    pub all: Vec<Session>,
}

/// A prompt on one line, cut, with nothing in it that a terminal obeys.
fn one_line(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = flat.chars().take(PROMPT).collect();
    let more = if cut.len() < flat.len() { "…" } else { "" };
    let drawn = crate::inert::written(crate::inert::Rule::Prompt, &cut);
    format!("{drawn}{more}")
}

/// The rows for what is typed after the command word, and their header. What
/// is typed is looked for in the ID and in the first prompt.
pub fn rows(sessions: &Sessions, typed: &str) -> Option<(String, Vec<Row>)> {
    let wanted = typed.strip_prefix(WORD)?.trim();
    // Columns that line up; the prompt is last, so it is what a narrow
    // terminal cuts, never how the session ended.
    let widest = |cells: &dyn Fn(&Session) -> usize| {
        let listed = sessions
            .all
            .iter()
            .filter(|session| session.first.is_some());
        listed.map(cells).max().unwrap_or(0)
    };
    let digits = widest(&|session| session.prompts.to_string().len());
    let end = widest(&|session| session.end.chars().count());
    let version = widest(&|session| session.version.chars().count());
    let items = (sessions.all.iter().enumerate()).map(|(order, session)| {
        let first = session.first.as_deref().unwrap_or_default();
        ([session.id.as_str(), first], order, session)
    });
    let (found, _) = rank::rank_fields(items, wanted, Source::Sessions);
    let rows = found
        .into_iter()
        .map(|session| row(session, wanted, (digits, end, version)))
        .collect();
    Some((sessions.header.clone(), rows))
}

fn row(session: &Session, letters: &str, (digits, ends, versions): (usize, usize, usize)) -> Row {
    let prompts = match &session.first {
        Some(first) => {
            let s = if session.prompts == 1 { " " } else { "s" };
            let text = one_line(first);
            let (count, end) = (session.prompts, &session.end);
            // Before the prompt, so it takes no width from the other rows.
            let mark = if session.program { PROGRAM } else { "" };
            let version = match versions {
                0 => String::new(),
                wide => format!("{:<wide$}  ", session.version),
            };
            format!("  {count:>digits$} prompt{s}  {end:<ends$}  {version}{mark}{text}")
        }
        None => String::new(),
    };
    Row {
        id: format!("{WORD}{}", session.id),
        label: session.id.clone(),
        marks: rank::marks(&session.id, letters),
        middle: format!("{}{prompts}", session.when),
        right: String::new(),
        off: session.off.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, prompts: usize, first: Option<&str>) -> Session {
        Session {
            id: id.into(),
            when: "21 Dec 14:02".into(),
            prompts,
            first: first.map(str::to_owned),
            end: "settled".into(),
            off: None,
            program: false,
            version: String::new(),
        }
    }

    #[test]
    fn a_row_is_one_line_and_what_is_typed_is_found_in_id_or_prompt() {
        let sessions = Sessions {
            header: "h".into(),
            all: vec![
                session("7f3a", 14, Some("Restore the\n 5 ms\u{1b}[2J default")),
                session("c41d", 1, Some(&"word ".repeat(60))),
                session("9d2f", 0, None),
            ],
        };
        let found = |typed: &str| {
            rows(&sessions, typed)
                .map(|(_, rows)| rows)
                .unwrap_or_default()
        };
        let all = found("/resume ");
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].id, "/resume 7f3a");
        assert!(
            all[0]
                .middle
                .starts_with("21 Dec 14:02  14 prompts  settled  Restore the 5 ms")
        );
        assert!(!all[0].middle.contains('\u{1b}'), "{:?}", all[0].middle);
        assert!(
            all[1]
                .middle
                .starts_with("21 Dec 14:02   1 prompt   settled  word word")
        );
        assert!(all[1].middle.ends_with('…'));
        assert_eq!(all[2].middle, "21 Dec 14:02");
        assert_eq!(found("/resume c4").len(), 1);
        assert_eq!(found("/resume restore THE").len(), 1);
        assert!(found("/resume nothing like it").is_empty());
        assert!(
            rows(&sessions, "/resume").is_none(),
            "that is the command's own row"
        );
    }
}
