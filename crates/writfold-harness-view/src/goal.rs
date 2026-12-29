//! A goal as the operator reads and types it (#1600, #1602, #1603, #1652):
//! what follows `/goal`, the words of its rows and its box. What holds a
//! session to it is the host's; nothing here decides.
mod boxed;
pub use boxed::{GoalBox, PlanOfferView};

/// The note's source in a request: the model's, not a row of the screen.
pub const NOTE: &str = "goal";
/// The host's row that opens a goal: its words and metadata.
pub const SET: &str = "goal-set";
/// A resumed session's open goal: it has its row on the status line and
/// none in the transcript.
pub const OPEN: &str = "goal-open";
/// The host's row that updates a goal's granted/left requests (`/goal more`).
pub const MORE: &str = "goal-more";
/// The internal row carrying remaining goal requests for the status meter (#1602).
pub const LEFT: &str = "goal-left";
/// The host's row that closes a goal: `said`, `dropped`, `passed CALL`,
/// `gates ...`, or `plan ...`.
pub const END: &str = "goal-end";
/// In a refused stop's rule, a goal's own refusal. No rule of a project
/// has a space in its id.
pub const REFUSAL: &str = "goal still open";
/// Before the goal's words on the last line of a rule's refusal.
pub const TOO: &str = "the goal is open too: ";
/// The host's line around the operator's words, as the prompt of the turn
/// an approval starts.
pub const PROMPT: &str = "Work until the goal is reached: ";
/// The most characters of the words, and of the command.
pub const MOST: usize = 300;
/// Default total model requests granted when `[goal] requests` is unset.
pub const DEFAULT_REQUESTS: u64 = 300;
/// Default early-end / claim stop bound when `[goal] stops` is unset.
pub const DEFAULT_STOPS: u64 = 8;

/// What says a goal in words is reached.
const SAID: &str = "when you say so: the agent can only ask you";
/// What says a goal with a command is.
const PASSES: &str = "when this exits 0 as the agent’s last call";

/// What kind of check says a goal is reached (#1602, #1603, #1652).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Check {
    Words,
    Command(String),
    Gate(String),
    Gates,
    Plan,
}

#[expect(
    clippy::derivable_impls,
    reason = "xtask opaque-macro rejects #[default] on enum variants"
)]
impl Default for Check {
    fn default() -> Self {
        Check::Words
    }
}

/// Approved plan snapshot carried by a `/goal plan` goal (#1652).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PlanSnap {
    pub run: String,
    pub ids: Vec<String>,
    pub opens: usize,
    pub bare: Vec<String>,
}

/// A goal as the operator stated it: words, check, allowance, and stop bound.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Stated {
    pub words: String,
    pub until: Option<String>,
    pub check: Check,
    /// Total model requests granted (0 means [`DEFAULT_REQUESTS`]).
    pub requests: u64,
    /// Early-end / claim stop bound (0 means [`DEFAULT_STOPS`]).
    pub stops: u64,
    /// KB run ID the goal is bound to (for `gate:<id>`, `gates`, and `plan`).
    pub run: Option<String>,
    /// Unix epoch seconds when approved (for gate receipt freshness, #1603).
    pub approved_at: i64,
    /// Approved plan snapshot (for `/goal plan`, #1652).
    pub plan_snap: Option<PlanSnap>,
}

impl Stated {
    /// Effective check, honouring legacy `until: Some(cmd)` when `check` is
    /// left at `Default`.
    pub fn effective_check(&self) -> Check {
        match (&self.check, &self.until) {
            (Check::Words, Some(cmd)) => Check::Command(cmd.clone()),
            (other, _) => other.clone(),
        }
    }

    /// Effective request grant (defaults to [`DEFAULT_REQUESTS`]).
    pub fn granted(&self) -> u64 {
        if self.requests == 0 {
            DEFAULT_REQUESTS
        } else {
            self.requests
        }
    }

    /// Effective stop/claim bound (defaults to [`DEFAULT_STOPS`]).
    pub fn stop_bound(&self) -> u64 {
        if self.stops == 0 {
            DEFAULT_STOPS
        } else {
            self.stops
        }
    }

    /// What stands for the goal where one line names it.
    pub fn shown(&self) -> &str {
        if !self.words.is_empty() {
            return &self.words;
        }
        match &self.check {
            Check::Command(cmd) => cmd,
            Check::Gate(id) => id,
            Check::Gates => "gates",
            Check::Plan => "plan",
            Check::Words => self.until.as_deref().unwrap_or_default(),
        }
    }

    /// The text of a [`SET`] / [`OPEN`] row:
    /// line 1: words, line 2: check spec, line 3: `requests stops` (when non-default).
    pub fn encode(&self) -> String {
        let spec = match self.effective_check() {
            Check::Words => String::new(),
            Check::Command(cmd) => cmd,
            Check::Gate(id) => format!("gate:{id}"),
            Check::Gates => "gates".to_owned(),
            Check::Plan => "plan".to_owned(),
        };
        if self.requests == 0 && self.stops == 0 {
            format!("{}\n{spec}", self.words)
        } else {
            format!(
                "{}\n{spec}\n{} {}",
                self.words,
                self.granted(),
                self.stop_bound()
            )
        }
    }

    pub fn decode(text: &str) -> Stated {
        let mut lines = text.split('\n');
        let words = lines.next().unwrap_or_default().to_owned();
        let spec = lines.next().unwrap_or_default();
        let (check, until) = if spec.is_empty() {
            (Check::Words, None)
        } else if spec == "gates" {
            (Check::Gates, None)
        } else if spec == "plan" {
            (Check::Plan, None)
        } else if let Some(id) = spec.strip_prefix("gate:") {
            (Check::Gate(id.to_owned()), None)
        } else {
            (Check::Command(spec.to_owned()), Some(spec.to_owned()))
        };
        let (requests, stops) = lines
            .next()
            .and_then(|line| {
                let mut parts = line.split_whitespace();
                let r = parts.next()?.parse::<u64>().ok()?;
                let s = parts.next()?.parse::<u64>().ok()?;
                Some((r, s))
            })
            .unwrap_or((0, 0));
        Stated {
            words,
            until,
            check,
            requests,
            stops,
            ..Stated::default()
        }
    }

    /// The bound of this goal, said in the box and by `/goal` (#1602).
    pub fn bound_for(requests: u64) -> String {
        format!("{requests} model requests in all, however many turns it takes")
    }

    /// Default bound line for callers without a custom request count.
    pub fn bound() -> String {
        Self::bound_for(DEFAULT_REQUESTS)
    }

    /// What says it is reached: a sentence, and an optional command under it.
    pub fn reached(&self) -> (String, Option<String>) {
        match self.effective_check() {
            Check::Command(command) => (PASSES.to_owned(), Some(command)),
            Check::Words => (SAID.to_owned(), None),
            Check::Gate(id) => (format!("when gate:{id} passes after now"), None),
            Check::Gates => ("when all owed gates pass after now".to_owned(), None),
            Check::Plan => (
                "when every step of the run’s plan is closed with its checks".to_owned(),
                None,
            ),
        }
    }
}

/// What the operator typed after `/goal`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Typed {
    Show,
    Done,
    Drop,
    More(u64),
    Set(Stated),
}

/// `/goal`, `/goal done`, `/goal drop`, `/goal more N`, `/goal plan`,
/// `/goal gates`, `/goal gate:<id>`, `/goal WORDS`, `/goal [WORDS] until "CMD"`.
pub fn typed(rest: &str) -> Result<Typed, String> {
    let rest = rest.trim();
    match rest {
        "" => return Ok(Typed::Show),
        "done" => return Ok(Typed::Done),
        "drop" => return Ok(Typed::Drop),
        "gates" => {
            return Ok(Typed::Set(Stated {
                check: Check::Gates,
                ..Stated::default()
            }));
        }
        "plan" => {
            return Ok(Typed::Set(Stated {
                check: Check::Plan,
                ..Stated::default()
            }));
        }
        _ => {}
    }
    if rest.chars().any(char::is_control) {
        return Err("a goal has no control character: nothing was opened".to_owned());
    }
    if let Some(arg) = rest.strip_prefix("more")
        && (arg.is_empty() || arg.starts_with(char::is_whitespace))
    {
        let n = arg
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|&n| n >= 1)
            .ok_or_else(|| "/goal more takes a positive number of requests".to_owned())?;
        return Ok(Typed::More(n));
    }
    if let Some(id) = rest.strip_prefix("gate:") {
        let id = id.trim();
        if id.is_empty() || id.contains(char::is_whitespace) {
            return Err("/goal gate:<id> names one gate id: nothing was opened".to_owned());
        }
        return Ok(Typed::Set(Stated {
            check: Check::Gate(id.to_owned()),
            ..Stated::default()
        }));
    }
    let quoted = rest
        .rsplit_once("until \"")
        .filter(|(words, tail)| (words.is_empty() || words.ends_with(' ')) && tail.ends_with('"'));
    let (words, until, check) = match quoted {
        Some((words, tail)) => {
            let command = tail.strip_suffix('"').unwrap_or(tail).trim();
            if command.is_empty() {
                return Err("`until` names no command: nothing was opened".to_owned());
            }
            (
                words.trim(),
                Some(command.to_owned()),
                Check::Command(command.to_owned()),
            )
        }
        None if rest.starts_with("until \"") => {
            return Err("the command after `until` ends with a quote: nothing was opened".into());
        }
        None => (rest, None, Check::Words),
    };
    let long = |text: &str| text.chars().count() > MOST;
    if long(words) || until.as_deref().is_some_and(long) {
        return Err(format!(
            "a goal's words and its command are at most {MOST} characters each: nothing was opened"
        ));
    }
    Ok(Typed::Set(Stated {
        words: words.to_owned(),
        until,
        check,
        ..Stated::default()
    }))
}

/// `/goal` while one is open: what stands, requests left, and every way to end it.
pub fn standing(stated: &Stated, early: usize) -> String {
    standing_with(stated, early, stated.granted())
}

/// [`standing`], showing `left` of `stated.granted()` model requests left (#1602).
pub fn standing_with(stated: &Stated, early: usize, left: u64) -> String {
    let (reached, command) = stated.reached();
    let granted = stated.granted();
    let stops = stated.stop_bound();
    let mut out = "this session is held to a goal".to_owned();
    let mut row = |name: &str, value: &str| out.push_str(&format!("\n{name:<16}{value}"));
    if !stated.words.is_empty() {
        row("goal", &stated.words);
    }
    row("reached", &reached);
    if let Some(command) = command {
        row("", &format!("$ {command}"));
    }
    row("bound", &Stated::bound_for(granted));
    let early = early.min(usize::try_from(stops).unwrap_or(usize::MAX));
    row(
        "now",
        &format!(
            "{left} of {granted} model requests left · early end {early} of {stops} in this turn"
        ),
    );
    out.push_str("\n\n/goal more N    add N model requests to this goal");
    out.push_str("\n/goal done      it is reached");
    out.push_str("\n/goal drop      stop holding to it; what runs now goes on as a plain turn");
    out
}

/// `/goal` while none is.
pub const NONE: &str = "goal: none\n\
                        /goal WORDS        hold the session to a goal in your words\n\
                        /goal until \"CMD\"  until a command passes\n\
                        /goal gate:<id>    until a gate passes after now\n\
                        /goal gates        until every owed gate passes after now\n\
                        /goal plan         until the run's plan closes with its checks";

/// A second goal while one is open.
pub fn second(stated: &Stated) -> String {
    format!(
        "a goal is open: {}\nnext: /goal done or /goal drop, then state the new one",
        stated.shown()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(words: &str, until: Option<&str>) -> Result<Typed, String> {
        let check = match until {
            Some(cmd) => Check::Command(cmd.to_owned()),
            None => Check::Words,
        };
        Ok(Typed::Set(Stated {
            words: words.into(),
            until: until.map(str::to_owned),
            check,
            ..Stated::default()
        }))
    }

    #[test]
    fn what_follows_goal_is_a_word_of_its_own_or_the_operators_words() {
        assert_eq!(typed(""), Ok(Typed::Show));
        assert_eq!(typed(" done "), Ok(Typed::Done));
        assert_eq!(typed("drop"), Ok(Typed::Drop));
        assert_eq!(typed("more 100"), Ok(Typed::More(100)));
        assert_eq!(
            typed("gates"),
            Ok(Typed::Set(Stated {
                check: Check::Gates,
                ..Stated::default()
            }))
        );
        assert_eq!(
            typed("gate:unit"),
            Ok(Typed::Set(Stated {
                check: Check::Gate("unit".into()),
                ..Stated::default()
            }))
        );
        assert_eq!(
            typed("plan"),
            Ok(Typed::Set(Stated {
                check: Check::Plan,
                ..Stated::default()
            }))
        );
        assert_eq!(typed("these are merged"), set("these are merged", None));
        assert_eq!(typed("until \"make check\""), set("", Some("make check")));
        assert_eq!(
            typed("ci is green until \"gh pr checks 7\""),
            set("ci is green", Some("gh pr checks 7"))
        );
        assert_eq!(typed("until \" make check \""), set("", Some("make check")));
        assert_eq!(typed("wait until merged"), set("wait until merged", None));
        for refused in [
            "more",
            "more 0",
            "more abc",
            "gate:",
            "gate:a b",
            "until \"\"",
            "until \"make",
            "a\u{1b}b",
        ] {
            assert!(typed(refused).is_err(), "{refused:?}");
        }
        assert!(typed(&"x".repeat(MOST)).is_ok());
        assert!(typed(&"x".repeat(MOST + 1)).is_err());
        let stated = Stated {
            words: String::new(),
            until: Some("make check".into()),
            check: Check::Command("make check".into()),
            ..Stated::default()
        };
        assert_eq!(stated.shown(), "make check");
        assert_eq!(Stated::decode(&stated.encode()), stated);
    }
}
