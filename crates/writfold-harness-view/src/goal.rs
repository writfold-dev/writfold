//! A goal as the operator reads and types it (#1600): what follows `/goal`,
//! the words of its rows and its box. What holds a session to it is the
//! host's; nothing here decides.
mod boxed;
pub use boxed::GoalBox;

use writfold_harness::engine::STOP_LIMIT;

/// The note's source in a request: the model's, not a row of the screen.
pub const NOTE: &str = "goal";
/// The host's row that opens a goal: its words, and the command when one
/// says it is reached, a line each.
pub const SET: &str = "goal-set";
/// A resumed session's open goal: it has its row on the status line and
/// none in the transcript.
pub const OPEN: &str = "goal-open";
/// The host's row that closes a goal: `said`, `dropped` or `passed CALL`.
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
/// What says a goal in words is reached.
const SAID: &str = "when you say so: the agent can only ask you";
/// What says a goal with a command is.
const PASSES: &str = "when this exits 0 as the agent’s last call";

/// A goal as the operator stated it: words, a command, or both.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Stated {
    pub words: String,
    pub until: Option<String>,
}

impl Stated {
    /// What stands for the goal where one line names it.
    pub fn shown(&self) -> &str {
        match (self.words.as_str(), &self.until) {
            ("", Some(command)) => command,
            (words, _) => words,
        }
    }

    /// The text of a [`SET`] row.
    pub fn encode(&self) -> String {
        let command = self.until.as_deref().unwrap_or_default();
        format!("{}\n{command}", self.words)
    }

    pub fn decode(text: &str) -> Stated {
        let (words, command) = text.split_once('\n').unwrap_or((text, ""));
        Stated {
            words: words.to_owned(),
            until: (!command.is_empty()).then(|| command.to_owned()),
        }
    }

    /// The bound of this step, said in the box and by `/goal`.
    pub fn bound() -> String {
        format!("a turn goes on past {STOP_LIMIT} early ends, then it stands and tells you")
    }

    /// What says it is reached: a sentence, and the command under it.
    pub fn reached(&self) -> (&'static str, Option<&str>) {
        match &self.until {
            Some(command) => (PASSES, Some(command)),
            None => (SAID, None),
        }
    }
}

/// What the operator typed after `/goal`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Typed {
    Show,
    Done,
    Drop,
    Set(Stated),
}

/// `/goal`, `/goal done`, `/goal drop`, `/goal WORDS`,
/// `/goal [WORDS] until "CMD"`; or the line that says why not. The words of
/// later steps are never a goal in words.
pub fn typed(rest: &str) -> Result<Typed, String> {
    let rest = rest.trim();
    let first = rest.split_whitespace().next().unwrap_or_default();
    match rest {
        "" => return Ok(Typed::Show),
        "done" => return Ok(Typed::Done),
        "drop" => return Ok(Typed::Drop),
        _ => {}
    }
    if first == "more" || first == "gates" || first.starts_with("gate:") {
        return Err(format!("/goal {first} comes later: nothing was opened"));
    }
    if rest.chars().any(char::is_control) {
        return Err("a goal has no control character: nothing was opened".to_owned());
    }
    let quoted = rest
        .rsplit_once("until \"")
        .filter(|(words, tail)| (words.is_empty() || words.ends_with(' ')) && tail.ends_with('"'));
    let (words, until) = match quoted {
        Some((words, tail)) => {
            let command = tail.strip_suffix('"').unwrap_or(tail).trim();
            if command.is_empty() {
                return Err("`until` names no command: nothing was opened".to_owned());
            }
            (words.trim(), Some(command.to_owned()))
        }
        None if rest.starts_with("until \"") => {
            return Err("the command after `until` ends with a quote: nothing was opened".into());
        }
        None => (rest, None),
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
    }))
}

/// `/goal` while one is open: what stands, and every way to end it.
/// `early`: the early ends of the turn that runs or ran last.
pub fn standing(stated: &Stated, early: usize) -> String {
    let (reached, command) = stated.reached();
    let mut out = "this session is held to a goal".to_owned();
    let mut row = |name: &str, value: &str| out.push_str(&format!("\n{name:<16}{value}"));
    if !stated.words.is_empty() {
        row("goal", &stated.words);
    }
    row("reached", reached);
    if let Some(command) = command {
        row("", &format!("$ {command}"));
    }
    row("bound", &Stated::bound());
    // The stop past the last one is counted too, and is no early end.
    let early = early.min(usize::from(STOP_LIMIT));
    row(
        "now",
        &format!("early end {early} of {STOP_LIMIT} in this turn"),
    );
    out.push_str("\n\n/goal done      it is reached");
    out.push_str("\n/goal drop      stop holding to it; what runs now goes on as a plain turn");
    out
}

/// `/goal` while none is.
pub const NONE: &str = "goal: none\n/goal WORDS        hold the session to a goal in your words\n\
                        /goal until \"CMD\"  until a command passes";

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
        Ok(Typed::Set(Stated {
            words: words.into(),
            until: until.map(str::to_owned),
        }))
    }

    #[test]
    fn what_follows_goal_is_a_word_of_its_own_or_the_operators_words() {
        assert_eq!(typed(""), Ok(Typed::Show));
        assert_eq!(typed(" done "), Ok(Typed::Done));
        assert_eq!(typed("drop"), Ok(Typed::Drop));
        assert_eq!(typed("these are merged"), set("these are merged", None));
        assert_eq!(typed("until \"make check\""), set("", Some("make check")));
        assert_eq!(
            typed("ci is green until \"gh pr checks 7\""),
            set("ci is green", Some("gh pr checks 7"))
        );
        assert_eq!(typed("until \" make check \""), set("", Some("make check")));
        assert_eq!(typed("wait until merged"), set("wait until merged", None));
        for refused in [
            "more 100",
            "gates",
            "gate:unit",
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
        };
        assert_eq!(stated.shown(), "make check");
        assert_eq!(Stated::decode(&stated.encode()), stated);
    }
}
