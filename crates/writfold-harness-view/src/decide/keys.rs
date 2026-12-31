//! The box's keys. Only what returns a reply leaves the box.
use super::letters::{chooses, meant, typed};
use super::{
    Box, FIRST_WORDS, Key, Reply, Tab,
    draft::{Draft, Row, careful, claim, grant, rows, wider},
};
use crate::scene::AskRow;
use writfold_harness::question::{Choice, Question};

fn digit(n: u8) -> Option<usize> {
    usize::from(n).checked_sub(1)
}

impl Box {
    /// The tabs, left to right.
    fn places(&self) -> Vec<Tab> {
        let requests = self.drafts.iter().map(|d| Tab::Request(d.request));
        let review = self.keeping.then_some(Tab::Review);
        requests.chain(review).collect()
    }

    /// Open the tab `by` places over, going round.
    fn turn(&mut self, by: isize) {
        let places = self.places();
        let at = places.iter().position(|tab| *tab == self.open).unwrap_or(0);
        let Some(len) = isize::try_from(places.len()).ok().filter(|len| *len > 1) else {
            return;
        };
        let to = isize::try_from(at)
            .unwrap_or(0)
            .saturating_add(by)
            .rem_euclid(len);
        if let Some(tab) = usize::try_from(to).ok().and_then(|to| places.get(to)) {
            self.move_to(*tab, false);
        }
    }

    /// Whether the focus is on a typed row.
    pub fn typing(&self, asks: &[AskRow]) -> bool {
        (self.draft().zip(self.asked(asks))).is_some_and(|(draft, ask)| draft.typing(ask))
    }

    /// Take one key. The replies it gives, none for anything but an answer.
    pub fn key(&mut self, key: Key, asks: &[AskRow]) -> Vec<Reply> {
        if !self.armed {
            return Vec::new();
        }
        // A key that is no character was meant for the box.
        if !matches!(key, Key::Char(_) | Key::Digit(_) | Key::Wheel(_)) {
            self.dropped = 0;
        }
        let typing = self.typing(asks);
        let key = if typing { typed(key) } else { meant(key) };
        self.stray &= !chooses(&key);
        match key {
            Key::Enter if self.stray => {}
            Key::Next => self.turn(1),
            Key::Prev => self.turn(-1),
            Key::Left if !typing => self.turn(-1),
            Key::Right if !typing => self.turn(1),
            Key::Char('d')
                if !typing
                    && self
                        .asked(asks)
                        .is_some_and(|ask| ask.detail.proposal().is_some())
                    && self.live() =>
            {
                self.dropped = 0;
                if let Some(draft) = self.draft_mut() {
                    draft.show_diff = !draft.show_diff;
                    draft.scroll = 0;
                }
            }
            // Every letter that is a key has been named by now.
            Key::Char(letter) if !typing && letter != ' ' => {
                self.dropped = self.dropped.saturating_add(1);
                self.stray = true;
            }
            key if self.live() => {
                if self.open == Tab::Review {
                    return self.review_key(key);
                }
                let Some(ask) = self.asked(asks) else {
                    return Vec::new();
                };
                if self.draft().is_some_and(|draft| draft.sent) {
                    return Vec::new();
                }
                return match &ask.question {
                    Some(question) => self.question_key(key, ask, question),
                    None => self.permission_key(key, ask),
                };
            }
            Key::Up
            | Key::Down
            | Key::PageDown
            | Key::PageUp
            | Key::Wheel(_)
            | Key::Left
            | Key::Right
            | Key::Digit(_)
            | Key::Enter
            | Key::Esc
            | Key::Yes
            | Key::No
            | Key::Other
            | Key::Char(_)
            | Key::Backspace
            | Key::Shorter
            | Key::Longer
            | Key::Click(_) => {}
        }
        Vec::new()
    }

    /// Send the answer, or keep it and open the next request.
    fn decide(&mut self, reply: Reply) -> Vec<Reply> {
        let keeping = self.keeping;
        let at = (self.drafts.iter()).position(|d| d.request == reply.request);
        let Some((at, draft)) = at.and_then(|at| Some((at, self.drafts.get_mut(at)?))) else {
            return Vec::new();
        };
        if !keeping {
            draft.sent = true;
            return vec![reply];
        }
        draft.kept = Some(reply);
        match self.next_open(at.saturating_add(1)) {
            Some(id) => self.move_to(Tab::Request(id), true),
            None => self.move_to(Tab::Review, true),
        }
        Vec::new()
    }

    /// Yes by `y`, `1` or its row. `sure`: the operator pressed Enter on it.
    fn yes(&mut self, ask: &AskRow, sure: bool) -> Vec<Reply> {
        let held = self.held;
        let Some(draft) = self.draft_mut() else {
            return Vec::new();
        };
        // A yes over rows not read shows the next of them (#1309).
        if !draft.seen_end && (sure || !held) {
            self.page(true);
            return Vec::new();
        }
        if !sure && (held || careful(ask)) {
            draft.focus = 0;
            return Vec::new();
        }
        let reply = draft.yes(ask);
        self.decide(reply)
    }

    fn no(&mut self, ask: &AskRow, sure: bool) -> Vec<Reply> {
        let held = self.held;
        let Some(draft) = self.draft_mut() else {
            return Vec::new();
        };
        if !sure && held {
            draft.focus = 1;
            return Vec::new();
        }
        let reply = draft.no(ask);
        self.decide(reply)
    }

    /// Confirm the focused row of a permission.
    fn confirm(&mut self, ask: &AskRow) -> Vec<Reply> {
        let Some(draft) = self.draft_mut() else {
            return Vec::new();
        };
        match draft.row(ask) {
            Some(Row::Yes) => self.yes(ask, true),
            Some(Row::No) => self.no(ask, true),
            Some(Row::Say) => {
                let reply = draft.other(ask);
                self.decide(reply)
            }
            Some(Row::Wider) => {
                draft.ticked = !draft.ticked;
                Vec::new()
            }
            Some(Row::Folders) => {
                draft.toggle_folders();
                Vec::new()
            }
            Some(Row::KeepFolders) => {
                draft.toggle_keep_folders();
                Vec::new()
            }
            Some(Row::Option(_)) | None => Vec::new(),
        }
    }

    fn permission_key(&mut self, key: Key, ask: &AskRow) -> Vec<Reply> {
        let held = self.held;
        let rows = rows(ask);
        let Some(draft) = self.draft_mut() else {
            return Vec::new();
        };
        let typing = draft.typing(ask);
        let last = rows.len().saturating_sub(1);
        match key {
            Key::Esc => return self.no(ask, true),
            Key::No => return self.no(ask, false),
            Key::Yes => return self.yes(ask, false),
            Key::Enter => return self.confirm(ask),
            Key::PageDown => self.page(true),
            Key::PageUp => self.page(false),
            Key::Wheel(down) => self.roll(down),
            Key::Up => draft.focus = draft.focus.saturating_sub(1),
            Key::Down => draft.focus = draft.focus.saturating_add(1).min(last),
            Key::Other => draft.focus = 2,
            Key::Char(' ') if !typing => match draft.row(ask) {
                Some(Row::Wider) => draft.ticked = !draft.ticked,
                Some(Row::Folders) => draft.toggle_folders(),
                Some(Row::KeepFolders) => draft.toggle_keep_folders(),
                _ => self.page(true),
            },
            Key::Char(letter) if typing => draft.typed.push(letter),
            Key::Backspace if typing => {
                draft.typed.pop();
            }
            Key::Digit(n) if !typing => return permission_digit(self, n, ask, &rows, held),
            Key::Click(at) if at <= last => {
                if draft.focus == at {
                    return self.confirm(ask);
                }
                draft.focus = at;
            }
            Key::Shorter | Key::Longer if wider(ask) && !ask.detail.exact => {
                let all = ask.argv.as_ref().map_or(FIRST_WORDS, Vec::len);
                let words = if key == Key::Shorter {
                    draft.words.saturating_sub(1)
                } else {
                    draft.words.saturating_add(1)
                };
                draft.words = words.clamp(FIRST_WORDS, all);
            }
            Key::Left
            | Key::Right
            | Key::Next
            | Key::Prev
            | Key::Digit(_)
            | Key::Char(_)
            | Key::Backspace
            | Key::Shorter
            | Key::Longer
            | Key::Click(_) => {}
        }
        Vec::new()
    }

    /// Enter on a question: the focused option, the ticked ones, or the
    /// typed words; nothing when there is nothing to send.
    fn send(&mut self, ask: &AskRow, question: &Question) -> Vec<Reply> {
        let Some(draft) = self.draft() else {
            return Vec::new();
        };
        let numbers = |picks: &[usize]| {
            let from_one = picks.iter().map(|pick| pick.saturating_add(1));
            Choice::Picks(from_one.collect())
        };
        let choice = match draft.row(ask) {
            Some(Row::Say) => {
                let text = draft.typed.trim();
                (!text.is_empty()).then(|| Choice::Typed(text.to_owned()))
            }
            Some(Row::Option(_)) if question.many => {
                (!draft.picked.is_empty()).then(|| numbers(&draft.picked))
            }
            // A grant's second row is its no (#956): nothing is chosen.
            Some(Row::Option(1)) if question.grant => Some(Choice::Dismissed),
            Some(Row::Option(index)) => Some(numbers(&[index])),
            Some(Row::Yes | Row::No | Row::Wider | Row::Folders | Row::KeepFolders) | None => None,
        };
        match choice.map(|choice| draft.chose(choice)) {
            Some(reply) => self.decide(reply),
            None => Vec::new(),
        }
    }

    fn question_key(&mut self, key: Key, ask: &AskRow, question: &Question) -> Vec<Reply> {
        let held = self.held;
        let rows = rows(ask);
        let last = rows.len().saturating_sub(1);
        let Some(draft) = self.draft_mut() else {
            return Vec::new();
        };
        let typing = draft.typing(ask);
        match key {
            // `y` only moves to Yes: a widening takes Enter on it.
            Key::Yes if grant(ask) || claim(ask) => draft.focus = 0,
            Key::No if claim(ask) => {
                let reply = draft.chose(Choice::Picks(vec![2]));
                return self.decide(reply);
            }
            Key::No if grant(ask) => {
                let reply = draft.chose(Choice::Dismissed);
                return self.decide(reply);
            }
            Key::Esc => {
                let reply = draft.chose(Choice::Dismissed);
                return self.decide(reply);
            }
            Key::Enter => return self.send(ask, question),
            Key::Up => draft.focus = draft.focus.saturating_sub(1),
            Key::Down => draft.focus = draft.focus.saturating_add(1).min(last),
            Key::Other if question.typed => draft.focus = last,
            Key::Char(letter) if typing => draft.typed.push(letter),
            Key::Backspace if typing => {
                draft.typed.pop();
            }
            Key::Char(' ') if question.many => {
                if let Some(Row::Option(index)) = draft.row(ask) {
                    draft.toggle(index);
                }
            }
            Key::Digit(n) => {
                let Some((at, row)) = digit(n).and_then(|at| Some((at, *rows.get(at)?))) else {
                    return Vec::new();
                };
                draft.focus = at;
                match row {
                    Row::Option(index) if question.many && !held => draft.toggle(index),
                    Row::Option(at)
                        if !question.many
                            && !held
                            && !((question.grant || question.claim) && at == 0) =>
                    {
                        return self.send(ask, question);
                    }
                    Row::Option(_)
                    | Row::Yes
                    | Row::No
                    | Row::Say
                    | Row::Wider
                    | Row::Folders
                    | Row::KeepFolders => {}
                }
            }
            Key::Click(at) if at <= last => {
                let again = draft.focus == at;
                draft.focus = at;
                match rows.get(at) {
                    Some(Row::Option(index)) if question.many => draft.toggle(*index),
                    _ if again => return self.send(ask, question),
                    _ => {}
                }
            }
            Key::PageDown | Key::PageUp | Key::Wheel(_) | Key::Left | Key::Right => {}
            Key::Next | Key::Prev | Key::Yes | Key::No | Key::Other | Key::Char(_) => {}
            Key::Backspace | Key::Shorter | Key::Longer | Key::Click(_) => {}
        }
        Vec::new()
    }

    /// The kept answers, in queue order, marked sent.
    fn submit(&mut self) -> Vec<Reply> {
        let kept = |draft: &mut Draft| {
            let reply = draft.kept.take()?;
            draft.sent = true;
            Some(reply)
        };
        self.drafts.iter_mut().filter_map(kept).collect()
    }

    fn back(&mut self) {
        if let Some(first) = self.drafts.first().map(|draft| draft.request) {
            self.move_to(Tab::Request(first), false);
        }
    }

    fn review_key(&mut self, key: Key) -> Vec<Reply> {
        match key {
            Key::Down => self.review_focus = 1,
            Key::Up => self.review_focus = 0,
            Key::PageDown | Key::Char(' ') => self.page_review(true, self.review_window),
            Key::PageUp => self.page_review(false, self.review_window),
            Key::Wheel(down) => self.page_review(down, 1),
            Key::Esc => self.back(),
            Key::Digit(n) if self.held => self.review_focus = usize::from(n == 2),
            Key::Digit(1) if self.review_end => return self.submit(),
            Key::Digit(2) => self.back(),
            Key::Enter if self.review_focus == 1 => self.back(),
            Key::Enter if self.review_end => return self.submit(),
            Key::Digit(1) | Key::Enter => self.page_review(true, self.review_window),
            Key::Click(at) if at < 2 => {
                if self.review_focus != at {
                    self.review_focus = at;
                } else if at == 1 {
                    self.back();
                } else if self.review_end {
                    return self.submit();
                }
            }
            Key::Left | Key::Right | Key::Next | Key::Prev | Key::Digit(_) => {}
            Key::Yes | Key::No | Key::Other | Key::Char(_) | Key::Backspace => {}
            Key::Shorter | Key::Longer | Key::Click(_) => {}
        }
        Vec::new()
    }
}

fn permission_digit(boxed: &mut Box, n: u8, ask: &AskRow, rows: &[Row], held: bool) -> Vec<Reply> {
    let Some((at, row)) = digit(n).and_then(|at| Some((at, *rows.get(at)?))) else {
        return Vec::new();
    };
    match row {
        Row::Yes => return boxed.yes(ask, false),
        Row::No => return boxed.no(ask, false),
        Row::Say => {
            if let Some(d) = boxed.draft_mut() {
                d.focus = at;
            }
        }
        Row::Wider => {
            if let Some(d) = boxed.draft_mut() {
                d.focus = at;
                d.ticked ^= !held;
            }
        }
        Row::Folders => {
            if let Some(d) = boxed.draft_mut() {
                d.focus = at;
                if !held {
                    d.toggle_folders();
                }
            }
        }
        Row::KeepFolders => {
            if let Some(d) = boxed.draft_mut() {
                d.focus = at;
                if !held {
                    d.toggle_keep_folders();
                }
            }
        }
        Row::Option(_) => {}
    }
    Vec::new()
}
