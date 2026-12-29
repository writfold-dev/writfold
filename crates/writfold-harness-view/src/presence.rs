//! What a session says of itself outside its rows (#1589): one word, for the
//! terminal's title, and one bell. Pure: the edge gives the clock and writes
//! the bytes.
use crate::decide::escape;
use writfold_harness::turn::Ended;

/// With no key for this long, nobody is looking.
pub const AWAY_MS: u64 = 60_000;
/// A turn that ran this long rings at its end.
pub const LONG_MS: u64 = 300_000;

/// Whose move it is. Exactly one holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Word {
    Working,
    /// A box or a question waits for the operator.
    Asking,
    /// Idle on the main agent, and an outside job's end will wake it.
    Waiting,
    /// Stands still because nothing wakes it or a limit/stop holds it.
    Held,
    Idle,
}

impl Word {
    pub fn as_str(self) -> &'static str {
        match self {
            Word::Working => "working",
            Word::Asking => "asking",
            Word::Waiting => "waiting",
            Word::Held => "held",
            Word::Idle => "idle",
        }
    }
}

impl From<writfold_harness::event::SessionWord> for Word {
    fn from(word: writfold_harness::event::SessionWord) -> Self {
        match word {
            writfold_harness::event::SessionWord::Working => Word::Working,
            writfold_harness::event::SessionWord::Asking => Word::Asking,
            writfold_harness::event::SessionWord::Waiting => Word::Waiting,
            writfold_harness::event::SessionWord::Held => Word::Held,
            writfold_harness::event::SessionWord::Idle => Word::Idle,
        }
    }
}

/// The word of a session: what waits for the operator comes before what runs.
pub fn word(busy: bool, asking: bool) -> Word {
    match (asking, busy) {
        (true, _) => Word::Asking,
        (false, true) => Word::Working,
        (false, false) => Word::Idle,
    }
}

/// The title's text, `<folder> · <word>`, of the folder's path. A folder's
/// name is anybody's: nothing in it reaches the terminal as a control.
pub fn title(folder: Option<&str>, word: Word) -> String {
    let name = folder.and_then(|path| path.rsplit('/').find(|part| !part.is_empty()));
    let shown = escape(name.unwrap_or("writfold"));
    let shown: String = shown.chars().filter(|c| !c.is_control()).collect();
    format!("{shown} \u{b7} {}", word.as_str())
}

/// `[screen] bell`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bell {
    /// When the session comes to ask, when a turn ends without the model's
    /// answer, and when a long one ends.
    All,
    /// Only when the session comes to ask.
    Asking,
    Off,
}

/// The session as it stands.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    pub ms: u64,
    /// The main agent's turn is at work.
    pub working: bool,
    /// The session is not up yet.
    pub starting: bool,
    pub asking: bool,
    /// How the main agent's last turn ended.
    pub ended: Option<Ended>,
    /// Canonical session word from `Engine::session_presence` when a goal,
    /// background task, or out-of-requests state stands (#950, #1604).
    pub session: Option<Word>,
}

/// What is to be written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Told {
    /// The title's word, when it is not the one written.
    pub title: Option<Word>,
    pub ring: bool,
}

/// What was said so far.
#[derive(Debug, Default)]
pub struct Presence {
    keyed: bool,
    /// When the last key was; the session's start counts as one.
    key_ms: u64,
    was: Option<Word>,
    titled: Option<Word>,
    /// When the turn at work began.
    since: Option<u64>,
}

impl Presence {
    /// The operator pressed a key, since the last [`Presence::tell`].
    pub fn key(&mut self) {
        self.keyed = true;
    }

    /// Whether the operator is within the 60s typing grace window while a
    /// draft, list, or screen is open (#950).
    pub fn typing_active(&self, now_ms: u64, composing: bool) -> bool {
        composing && (self.keyed || now_ms.saturating_sub(self.key_ms) < AWAY_MS)
    }

    /// Clock time (ms) when typing grace ends, so the loop wakes once at 60s
    /// without polling (#950).
    pub fn typing_grace_due(&self, now_ms: u64, composing: bool) -> Option<u64> {
        if !composing || self.keyed {
            return None;
        }
        let end = self.key_ms.saturating_add(AWAY_MS);
        (now_ms < end).then_some(end)
    }

    /// The title is no longer this session's: another program had the
    /// terminal.
    pub fn retitle(&mut self) {
        self.titled = None;
    }

    /// Follow the session. One bell at most, and only for what has just
    /// happened: nothing is rung twice, and nothing later.
    pub fn tell(&mut self, now: Now, bell: Bell) -> Told {
        if std::mem::take(&mut self.keyed) {
            self.key_ms = now.ms;
        }
        let word = if now.asking {
            Word::Asking
        } else {
            now.session
                .unwrap_or_else(|| word(now.working || now.starting, false))
        };
        let asks = word == Word::Asking && self.was != Some(Word::Asking);
        let held = word == Word::Held && self.was != Some(Word::Held);
        self.was = Some(word);
        let mut ended = false;
        if now.working {
            self.since.get_or_insert(now.ms);
        } else if let Some(since) = self.since.take() {
            let long = now.ms.saturating_sub(since) >= LONG_MS;
            let unanswered = now.ended.is_some_and(|how| how != Ended::Settled);
            ended = long || unanswered;
        }
        let due = match bell {
            Bell::All => asks || held || ended,
            Bell::Asking => asks || held,
            Bell::Off => false,
        };
        let title = (self.titled != Some(word)).then_some(word);
        self.titled = Some(word);
        Told {
            title,
            ring: due && now.ms.saturating_sub(self.key_ms) >= AWAY_MS,
        }
    }
}

#[cfg(test)]
mod tests;
