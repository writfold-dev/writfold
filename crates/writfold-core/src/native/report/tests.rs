//! The whole table of standings, states and facts.
use super::*;

const STATES: [State; 6] = [
    State::Draft,
    State::Sending,
    State::Opened,
    State::Sent,
    State::Known,
    State::Dropped,
];

#[test]
fn over_every_standing_state_and_fact() {
    let (mut sent, mut asked) = (0, 0);
    for standing in [Standing::Held, Standing::Ask, Standing::Off] {
        for state in STATES {
            for n in 0..16 {
                let facts = Facts {
                    state,
                    ours: n & 1 != 0,
                    denied: n & 2 != 0,
                    answered: n & 4 != 0,
                    secret: n & 8 != 0,
                };
                let needs_answer = standing == Standing::Ask || facts.secret;
                let open = matches!(state, State::Draft | State::Opened);
                let clean = standing != Standing::Off && facts.ours && !facts.denied && open;
                let verdict = sendable(standing, &facts);
                match verdict {
                    Verdict::Send => {
                        sent += 1;
                        assert!(clean, "{standing:?} {facts:?}");
                        assert!(!needs_answer || facts.answered, "{standing:?} {facts:?}");
                    }
                    Verdict::Ask => {
                        asked += 1;
                        assert!(clean && needs_answer && !facts.answered);
                    }
                    Verdict::Refuse(why) => {
                        assert!(!clean, "{standing:?} {facts:?} {why:?}");
                        let expected = if standing == Standing::Off {
                            Why::Off
                        } else if !facts.ours {
                            Why::NotOurs
                        } else if facts.denied {
                            Why::Denied
                        } else if state == State::Sending {
                            Why::Unresolved
                        } else {
                            Why::Closed
                        };
                        assert_eq!(why, expected, "{standing:?} {facts:?}");
                    }
                }
            }
        }
    }
    // In the two open states: held sends unless an unanswered secret; ask sends
    // only what was answered.
    assert_eq!((sent, asked), (10, 6));
}
