//! The rows of `/reports` (#890): the report drafts of this KB, newest
//! first. A draft that was sent, or is on the tracker already, is an off row
//! that names the issue.
use crate::{
    decide::escape,
    list::Row,
    rank::{self, Source},
};

/// The command word and the space the list of drafts follows.
pub const WORD: &str = "/reports ";

/// One draft, as the list shows it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Listed {
    pub id: String,
    /// When the fault was first met.
    pub when: String,
    pub about: String,
    pub kind: String,
    pub title: String,
    /// The count of times it was met, or `host`.
    pub right: String,
    /// Why it cannot be opened: what became of it.
    pub off: Option<String>,
}

/// The drafts as read when the list opened.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Drafts {
    /// What Enter does, or why there is nothing to list.
    pub header: String,
    pub all: Vec<Listed>,
}

/// The rows for what is typed after the command word, and their header. What
/// is typed is looked for in the ID, the name and the title.
pub fn rows(drafts: &Drafts, typed: &str) -> Option<(String, Vec<Row>)> {
    let wanted = typed.strip_prefix(WORD)?.trim();
    let widest = |cell: &dyn Fn(&Listed) -> &str| {
        let open = drafts.all.iter().filter(|one| one.off.is_none());
        open.map(|one| cell(one).chars().count()).max().unwrap_or(0)
    };
    let abouts = widest(&|one| &one.about);
    let kinds = widest(&|one| &one.kind);
    let items = (drafts.all.iter().enumerate()).map(|(order, one)| {
        (
            [one.id.as_str(), one.about.as_str(), one.title.as_str()],
            order,
            one,
        )
    });
    let (found, _) = rank::rank_fields(items, wanted, Source::Reports);
    let rows = found
        .into_iter()
        .map(|one| {
            let middle = match one.off {
                Some(_) => one.when.clone(),
                None => format!(
                    "{}  {:<abouts$}  {:<kinds$}  {}",
                    one.when,
                    escape(&one.about),
                    one.kind,
                    escape(&one.title)
                ),
            };
            Row {
                id: format!("{WORD}{}", one.id),
                label: one.id.clone(),
                marks: rank::marks(&one.id, wanted),
                middle,
                right: one.right.clone(),
                off: one.off.clone(),
            }
        })
        .collect();
    Some((drafts.header.clone(), rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_is_found_by_its_title_and_a_settled_one_is_off() {
        let one = |id: &str, title: &str, off: Option<&str>| Listed {
            id: id.into(),
            when: "22 Dec 14:02".into(),
            about: "search".into(),
            kind: "bug".into(),
            title: title.into(),
            off: off.map(str::to_owned),
            ..Listed::default()
        };
        let drafts = Drafts {
            header: "h".into(),
            all: vec![
                one("3fa9", "Fewer\u{1b}[2J rows", None),
                one("0b77", "Old", Some("sent as #12")),
            ],
        };
        let found = |typed: &str| {
            rows(&drafts, typed)
                .map(|(_, rows)| rows)
                .unwrap_or_default()
        };
        assert_eq!(found("/reports ").len(), 2);
        assert_eq!(found("/reports fewer").len(), 1);
        assert_eq!(found("/reports ")[0].id, "/reports 3fa9");
        assert!(!found("/reports ")[0].middle.contains('\u{1b}'));
        assert_eq!(found("/reports ")[1].middle, "22 Dec 14:02");
        assert_eq!(found("/reports ")[1].off.as_deref(), Some("sent as #12"));
        assert!(rows(&drafts, "/reports").is_none());
    }
}
