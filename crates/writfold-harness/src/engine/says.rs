//! What each mode would ask of the session's own agent, and who says so
//! (#1435): the same statements and the same `decide` that judge a call.
//! What one call adds, a rule of the policy or an answer about that call, is
//! no part of it.
use super::approvals::held::Form;
use super::{Engine, approvals::lasts};
use crate::event::{Command, Lasts, ModesShown, Now, Row, Says, View};
use crate::standings::{Reach, ScopeKind};
use writfold_core::guard::Decision;
use writfold_core::native::approval::{self, Mode, Standing};
use writfold_core::native::authority::{self, Act, At, By, Effect, Word};

fn scope_kinds(row: Row) -> &'static [ScopeKind] {
    match row {
        Row::Change => &[ScopeKind::Change],
        Row::Commit => &[ScopeKind::Commit],
        Row::Network => &[ScopeKind::Network],
        Row::Web => &[ScopeKind::Web],
        Row::ReadOutside | Row::SignIn => &[ScopeKind::Read],
        Row::WriteOutside => &[ScopeKind::Write],
        Row::Push => &[ScopeKind::Push, ScopeKind::Publish],
        Row::Publish => &[ScopeKind::Publish],
        Row::Delivery => &[ScopeKind::Deliver],
        Row::Outside => &[ScopeKind::Outside],
        Row::Reserved => &[],
    }
}

/// The effect a row is about, and the word of a file that speaks of it.
fn of(row: Row) -> (Act, At, Option<Reach>) {
    match row {
        Row::Change => (Act::Write, At::Tree, Some(Reach::Change)),
        Row::Commit => (Act::Commit, At::Tree, Some(Reach::Commit)),
        Row::Network => (Act::Reach, At::Beyond, Some(Reach::Network)),
        Row::Web => (Act::Fetch, At::Beyond, Some(Reach::Web)),
        Row::ReadOutside => (Act::Read, At::Beyond, Some(Reach::Folders)),
        Row::SignIn => (Act::Read, At::Guarded, Some(Reach::Folders)),
        Row::WriteOutside => (Act::Write, At::Beyond, Some(Reach::Folders)),
        Row::Push => (Act::Push, At::Beyond, Some(Reach::Publish)),
        Row::Publish => (Act::Publish, At::Tree, Some(Reach::Publish)),
        Row::Delivery => (Act::Deliver, At::Tree, Some(Reach::Deliver)),
        Row::Outside => (Act::Run, At::Guarded, Some(Reach::Outside)),
        Row::Reserved => (Act::Write, At::Reserved, None),
    }
}

/// Whether Core keeps a folder asked for so for the session.
fn folder_kept(write: bool, secret: bool) -> bool {
    let path = Vec::new();
    approval::grantable(&approval::Folder {
        path,
        write,
        secret,
    })
}

/// How long a yes to `row` lasts. What a sign-in folder or a folder to write
/// gets is what `grantable` says, which the box's offer asks too.
fn kept_for(row: Row, mode: Mode, unsaid: bool) -> Lasts {
    let once = |kept: bool| if kept { Lasts::Folder } else { Lasts::Once };
    match row {
        Row::SignIn => once(folder_kept(false, true)),
        Row::WriteOutside => once(folder_kept(true, false)),
        Row::Web => Lasts::Site,
        Row::Change
        | Row::Commit
        | Row::Network
        | Row::ReadOutside
        | Row::Push
        | Row::Publish
        | Row::Delivery
        | Row::Outside
        | Row::Reserved => (of(row).2).map_or(Lasts::Once, |reach| lasts(reach, mode, unsaid)),
    }
}

impl Engine {
    fn says(&self, mode: Mode, row: Row) -> Says {
        let (act, at, reach) = of(row);
        let mut said = self.authority_in(mode);
        // A site on no list, by a name no file can hold.
        let mut name = Vec::new();
        if row == Row::Web {
            self.web_said(&mut said);
            name = self.names.numbers(&["\u{0}unlisted".to_owned()]);
        }
        let effect = Effect {
            act,
            at,
            name,
            call: 0,
        };
        let own = authority::decide(&said, &effect, !self.no_operator, true);
        // The yes to the network is in force in flow, and `/mode` says so.
        if row == Row::Network && mode == Mode::Flow && self.network_given() {
            said.extend(authority::answer_whole(0, &effect));
        }
        let decided = authority::decide(&said, &effect, !self.no_operator, true);
        let now = match decided.word {
            Decision::Pass => Now::Runs,
            Decision::Ask => Now::Asks,
            Decision::Deny => Now::Refused,
        };
        let off = |word: Option<Standing>| word == Some(Standing::Off);
        let both = reach.is_some_and(|reach| {
            off(self.standings.operator.get(reach)) && off(self.standings.project.get(reach))
        });
        let by = match now {
            Now::Refused if both => vec![By::OwnFile, By::Project],
            Now::Runs | Now::Asks | Now::Refused => vec![decided.by],
        };
        let word = match decided.word {
            Decision::Pass => Word::Hold,
            Decision::Ask => Word::Ask,
            Decision::Deny => Word::No,
        };
        let source = self
            .standings
            .rules
            .source_for(scope_kinds(row), word, decided.by);
        Says {
            row,
            now,
            by,
            lasts: kept_for(row, mode, own.by == By::Nobody),
            source,
        }
    }

    /// Whether a command in open stays in the sandbox whatever it is: the
    /// row `/mode` shows for a command outside, asked of the same decision.
    pub(super) fn open_kept(&self) -> bool {
        self.says(Mode::Open, Row::Outside).now == Now::Refused
    }

    /// The yeses of this session that still count, per row.
    fn allowed_rows(&self) -> Vec<(Row, usize)> {
        if !self.approvals_count() {
            return Vec::new();
        }
        let held =
            |of: fn(&Form) -> bool| (self.answers.iter()).filter(|held| of(&held.form)).count();
        let folders = self.kept_folders().len();
        let all = [
            (
                Row::Commit,
                held(|form| matches!(form, Form::Branch { .. })),
            ),
            (Row::Network, held(|form| matches!(form, Form::Words(_)))),
            (Row::Web, held(|form| matches!(form, Form::Origin(_)))),
            (Row::ReadOutside, folders),
            (Row::Outside, held(|form| matches!(form, Form::Run { .. }))),
        ];
        all.into_iter().filter(|(_, count)| *count > 0).collect()
    }

    /// Everything `/mode` shows.
    pub fn modes_shown(&self) -> ModesShown {
        let all = [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open];
        let rows = |mode| Row::ALL.map(|row| self.says(mode, row)).to_vec();
        let listed = self.standings.web_operator.iter();
        // A project that is its own KB is read twice.
        let mut never: Vec<String> = Vec::new();
        for words in &self.standings.never_outside {
            let words = words.join(" ");
            if !never.contains(&words) {
                never.push(words);
            }
        }
        ModesShown {
            modes: all.map(|mode| (mode, rows(mode))).to_vec(),
            allowed: self.allowed_rows(),
            work: self.work.len(),
            sites: listed
                .filter(|origin| self.standings.web_allowed(origin))
                .count(),
            never,
        }
    }

    /// The operator typed `/mode`.
    pub(super) fn show_modes(&self, out: &mut Vec<Command>) {
        out.push(Command::Show(View::Modes(Box::new(self.modes_shown()))));
    }
}
