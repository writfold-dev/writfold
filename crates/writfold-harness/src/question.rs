//! The `ask` tool's question (#549): what the model put to the operator,
//! how it travels in a call's arguments, and how an answer is read.
//!
//! `shape` and the pick kernels are `native::asked`'s, proved
//! (`shape_bounds`, `answer_within_options`): a malformed call is refused
//! whole, never repaired, and only a choice that was offered is recorded.
use writfold_core::native::asked;

/// The separators of a call's arguments: records and fields. Neither may
/// occur in a question's text.
const RECORD: char = '\u{1e}';
const FIELD: char = '\u{1f}';

/// One question: two to four options, one choice or several, and perhaps
/// a typed answer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Question {
    pub text: String,
    /// Each option's label and its line of explanation.
    pub options: Vec<(String, String)>,
    pub many: bool,
    pub typed: bool,
    /// The host's own question whose yes widens what commands see (#956):
    /// its first option is yes, its second no, and the box starts on no.
    /// An `ask` call cannot make one.
    pub grant: bool,
    /// The model's claim that the session's goal is reached: the options
    /// are the host's, yes then no, the box starts on no and no one key
    /// gives the yes. A typed answer is a no.
    pub claim: bool,
}

/// What the operator answered.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Choice {
    /// The options picked, counted from 1, in increasing order.
    Picks(Vec<usize>),
    /// A typed answer, given whole.
    Typed(String),
    /// Esc: no answer. The model decides again; this is not an interrupt.
    Dismissed,
}

impl Question {
    /// The call's arguments for this question.
    pub fn encode(&self) -> String {
        let mut out = format!("{}{FIELD}{}", u8::from(self.many), u8::from(self.typed));
        if let Some(word) = match (self.grant, self.claim) {
            (true, _) => Some('1'),
            (false, true) => Some('c'),
            (false, false) => None,
        } {
            out.push(FIELD);
            out.push(word);
        }
        for (label, says) in &self.options {
            out.push(RECORD);
            out.push_str(label);
            out.push(FIELD);
            out.push_str(says);
        }
        out
    }

    /// The question of a call: its subject and arguments. None when the
    /// arguments are not what [`Question::encode`] writes.
    pub fn parse(text: &str, args: &str) -> Option<Question> {
        let mut records = args.split(RECORD);
        let mut flags = records.next()?.split(FIELD);
        let (many, typed) = (flags.next()?, flags.next()?);
        let (grant, claim) = match flags.next() {
            None => (false, false),
            Some("1") => (true, false),
            Some("c") => (false, true),
            Some(_) => return None,
        };
        let flag = |word: &str| match word {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        };
        let options = records
            .map(|record| {
                let (label, says) = record.split_once(FIELD)?;
                Some((label.to_owned(), says.to_owned()))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Question {
            text: text.to_owned(),
            options,
            many: flag(many)?,
            typed: flag(typed)?,
            grant,
            claim,
        })
    }

    /// Why the call is malformed, or None when its shape is within bounds.
    pub fn flaw(&self) -> Option<String> {
        let size = |text: &str| text.chars().count();
        let labels: Vec<usize> = self.options.iter().map(|(l, _)| size(l)).collect();
        let distinct = self.options.iter().enumerate().all(|(at, (label, _))| {
            !self
                .options
                .iter()
                .take(at)
                .any(|(other, _)| other == label)
        });
        let ok = asked::shape(
            self.options.len(),
            distinct,
            labels.iter().copied().min().unwrap_or(0),
            labels.iter().copied().max().unwrap_or(0),
            (self.options.iter().map(|(_, says)| size(says)))
                .max()
                .unwrap_or(0),
            size(&self.text),
        );
        (!ok).then(|| {
            format!(
                "an ask needs a question of 1 to {} characters and {} to {} options with distinct, \
                 non-empty labels of at most {} characters and lines of at most {}; it was refused whole",
                asked::MAX_QUESTION,
                asked::FEWEST_OPTIONS,
                asked::MOST_OPTIONS,
                asked::MAX_LABEL,
                asked::MAX_SAYS
            )
        })
    }

    /// Whether this choice may be recorded for this question: only options
    /// that were offered, in order, and a typed answer only where typing
    /// was offered (`answer_within_options`).
    pub fn accepts(&self, choice: &Choice) -> bool {
        match choice {
            Choice::Dismissed => true,
            Choice::Typed(text) => asked::typed_ok(self.typed, text.trim().len()),
            Choice::Picks(picks) => {
                let mut previous = 0;
                asked::count_ok(self.many, picks.len())
                    && picks.iter().all(|&pick| {
                        let ok = asked::pick_ok(self.options.len(), previous, pick);
                        previous = pick;
                        ok
                    })
            }
        }
    }

    /// What the model reads: the answer in the operator's words, or why
    /// there is none. Picked options are named by number and label.
    pub fn result(&self, choice: &Choice, request: u64) -> String {
        match choice {
            Choice::Dismissed => "unanswered: dismissed by the operator".to_owned(),
            Choice::Typed(text) => {
                let lead = match self.claim {
                    true => "answered by the operator: no, and wrote",
                    false => "answered by the operator, who wrote",
                };
                format!(
                    "{lead}: {}\n# answered=operator typed source=operator:ask#{request}",
                    text.trim()
                )
            }
            Choice::Picks(picks) => {
                let named: Vec<String> = picks
                    .iter()
                    .filter_map(|&pick| {
                        let (label, _) = self.options.get(pick.checked_sub(1)?)?;
                        Some(format!("{pick}. {label}"))
                    })
                    .collect();
                let numbers: Vec<String> = picks.iter().map(usize::to_string).collect();
                format!(
                    "answered by the operator: {}\n# answered=operator choice={}/{} source=operator:ask#{request}",
                    named.join("; "),
                    numbers.join(","),
                    self.options.len()
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(options: usize) -> Question {
        Question {
            text: "Which default?".into(),
            options: (1..=options)
                .map(|n| (format!("option {n}"), format!("says {n}")))
                .collect(),
            many: false,
            typed: true,
            grant: false,
            claim: false,
        }
    }

    #[test]
    fn a_question_travels_in_a_calls_arguments() {
        let q = question(3);
        assert_eq!(Question::parse(&q.text, &q.encode()), Some(q));
        assert_eq!(Question::parse("q", "nonsense"), None);
    }

    #[test]
    fn a_claim_travels_as_one_and_a_typed_answer_to_it_is_a_no() {
        let claim = Question {
            claim: true,
            ..question(2)
        };
        let read = Question::parse(&claim.text, &claim.encode());
        assert_eq!(read, Some(claim.clone()));
        let typed = claim.result(&Choice::Typed("yes".into()), 7);
        assert!(typed.starts_with("answered by the operator: no, and wrote: yes"));
        assert_ne!(typed, claim.result(&Choice::Picks(vec![1]), 7));
    }

    #[test]
    fn one_or_five_options_are_refused_whole() {
        assert!(question(1).flaw().is_some());
        assert!(question(2).flaw().is_none());
        assert!(question(4).flaw().is_none());
        assert!(question(5).flaw().is_some());
        let mut twin = question(2);
        twin.options[1].0 = twin.options[0].0.clone();
        assert!(twin.flaw().is_some(), "labels are distinct");
        let mut empty = question(2);
        empty.options[0].0.clear();
        assert!(empty.flaw().is_some(), "labels are not empty");
        let mut long = question(2);
        long.text = "x".repeat(301);
        assert!(long.flaw().is_some());
    }

    #[test]
    fn only_a_choice_that_was_offered_is_accepted() {
        let single = question(3);
        assert!(single.accepts(&Choice::Picks(vec![2])));
        assert!(!single.accepts(&Choice::Picks(vec![4])), "past the last");
        assert!(!single.accepts(&Choice::Picks(vec![0])));
        assert!(!single.accepts(&Choice::Picks(vec![])), "empty");
        assert!(
            !single.accepts(&Choice::Picks(vec![1, 2])),
            "one choice only"
        );
        let many = Question {
            many: true,
            ..question(3)
        };
        assert!(many.accepts(&Choice::Picks(vec![1, 3])));
        assert!(!many.accepts(&Choice::Picks(vec![3, 1])), "increasing");
        assert!(!many.accepts(&Choice::Picks(vec![2, 2])));
        let closed = Question {
            typed: false,
            grant: false,
            claim: false,
            ..question(2)
        };
        assert!(
            !closed.accepts(&Choice::Typed("mine".into())),
            "typing not offered"
        );
        assert!(single.accepts(&Choice::Typed("mine".into())));
        assert!(!single.accepts(&Choice::Typed("  ".into())));
        assert!(closed.accepts(&Choice::Dismissed));
    }

    #[test]
    fn the_result_names_the_answer_and_marks_the_operators_words() {
        let q = question(3);
        let one = q.result(&Choice::Picks(vec![2]), 3);
        assert!(one.starts_with("answered by the operator: 2. option 2"));
        assert!(one.contains("# answered=operator choice=2/3 source=operator:ask#3"));
        let typed = q.result(&Choice::Typed(" 7 ms ".into()), 4);
        assert!(typed.starts_with("answered by the operator, who wrote: 7 ms"));
        assert_eq!(
            q.result(&Choice::Dismissed, 5),
            "unanswered: dismissed by the operator"
        );
    }
}
