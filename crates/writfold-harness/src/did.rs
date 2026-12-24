//! What a call did, as its tool states it (#908): the first words of the
//! call's receipt, and a line of the result the model is given. One text for
//! both, so the screen never says more than the model was told; the journal
//! holds the same words and reads them back.

/// One thing a call did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Did {
    /// The command ended with this code; `None` when a signal ended it.
    Exit(Option<i32>),
    TimedOut {
        after_s: u64,
    },
    /// The operator stopped it.
    Stopped,
    /// An existing file was changed, in this many places.
    Edited {
        places: u64,
    },
    Created {
        lines: u64,
    },
    /// Files of the work tree a command changed.
    Changed {
        files: u64,
    },
    /// What it changed is not known.
    Unknown,
    /// It ran where changes are not observed.
    Unobserved,
    /// Files changed while it ran, and nothing tells whether it changed
    /// them: it was not contained.
    Unattributed,
    /// The operator answered the question.
    Answered,
    Unanswered,
}

fn count(n: u64, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

impl Did {
    pub fn words(self) -> String {
        match self {
            Did::Exit(Some(code)) => format!("exit {code}"),
            Did::Exit(None) => "ended by a signal".to_owned(),
            Did::TimedOut { after_s } => format!("timed out after {after_s} s"),
            Did::Stopped => "stopped by the operator".to_owned(),
            Did::Edited { places: 1 } => "edited".to_owned(),
            Did::Edited { places } => format!("edited {}", count(places, "place")),
            Did::Created { lines } => format!("created: {}", count(lines, "line")),
            Did::Changed { files } => format!("changed {}", count(files, "file")),
            Did::Unknown => "changes unknown".to_owned(),
            Did::Unobserved => "changes not observed".to_owned(),
            Did::Unattributed => "changes not attributed".to_owned(),
            Did::Answered => "answered".to_owned(),
            Did::Unanswered => "unanswered".to_owned(),
        }
    }

    /// The words read back; `None` for any other text.
    pub fn parse(words: &str) -> Option<Did> {
        let number = |text: &str| text.split(' ').next()?.parse::<u64>().ok();
        let read = if let Some(code) = words.strip_prefix("exit ") {
            Did::Exit(Some(code.parse().ok()?))
        } else if let Some(rest) = words.strip_prefix("timed out after ") {
            Did::TimedOut {
                after_s: number(rest)?,
            }
        } else if let Some(rest) = words.strip_prefix("edited ") {
            Did::Edited {
                places: number(rest)?,
            }
        } else if let Some(rest) = words.strip_prefix("created: ") {
            Did::Created {
                lines: number(rest)?,
            }
        } else if let Some(rest) = words
            .strip_prefix("changed ")
            .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        {
            Did::Changed {
                files: number(rest)?,
            }
        } else {
            [
                Did::Exit(None),
                Did::Stopped,
                Did::Edited { places: 1 },
                Did::Unknown,
                Did::Unobserved,
                Did::Unattributed,
                Did::Answered,
                Did::Unanswered,
            ]
            .into_iter()
            .find(|did| did.words() == words)?
        };
        (read.words() == words).then_some(read)
    }

    /// Whether the call did not do what was asked: its head is red. It is
    /// not a gate result, and no rule reads it.
    pub fn failed(self) -> bool {
        match self {
            Did::Exit(code) => code != Some(0),
            Did::TimedOut { .. } | Did::Stopped => true,
            Did::Edited { .. }
            | Did::Created { .. }
            | Did::Changed { .. }
            | Did::Unknown
            | Did::Unobserved
            | Did::Unattributed
            | Did::Answered
            | Did::Unanswered => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_reads_back_as_what_was_done() {
        let mut all = vec![
            Did::Exit(None),
            Did::Exit(Some(-1)),
            Did::Stopped,
            Did::Unknown,
            Did::Unobserved,
            Did::Unattributed,
            Did::Answered,
            Did::Unanswered,
        ];
        for n in [0, 1, 2, 137] {
            all.extend([
                Did::Exit(i32::try_from(n).ok()),
                Did::TimedOut { after_s: n },
                Did::Edited { places: n },
                Did::Created { lines: n },
                Did::Changed { files: n },
            ]);
        }
        for did in all {
            assert_eq!(Did::parse(&did.words()), Some(did), "{}", did.words());
        }
        for text in [
            "",
            "exit",
            "exit x",
            "changed",
            "changed 2 filez",
            "unknown",
        ] {
            assert_eq!(Did::parse(text), None, "{text}");
        }
    }

    #[test]
    fn only_a_zero_exit_is_a_command_that_did_what_was_asked() {
        assert!(!Did::Exit(Some(0)).failed());
        for did in [
            Did::Exit(Some(1)),
            Did::Exit(None),
            Did::Stopped,
            Did::TimedOut { after_s: 1 },
        ] {
            assert!(did.failed(), "{did:?}");
        }
    }
}
