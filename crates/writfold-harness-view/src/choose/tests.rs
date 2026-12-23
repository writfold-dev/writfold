//! The reducer's law (L5 of the install RFC): only what was ticked is
//! answered. Every sequence of keys up to a length is tried.
use super::{Chooser, Key, List, Row};

const KEYS: [Key; 7] = [
    Key::Up,
    Key::Down,
    Key::Toggle,
    Key::Digit(1),
    Key::Digit(3),
    Key::Digit(7),
    Key::Digit(0),
];
const LONGEST: u32 = 6;

fn list(rows: usize) -> List {
    let row = |n: usize| Row {
        id: format!("r{n}"),
        ..Row::default()
    };
    List {
        rows: (0..rows).map(row).collect(),
        ..List::default()
    }
}

/// The keys of sequence number `n` of this length.
fn sequence(mut n: usize, length: u32) -> Vec<Key> {
    (0..length)
        .map(|_| {
            let key = KEYS.get(n % KEYS.len()).copied().unwrap_or(Key::Up);
            n /= KEYS.len();
            key
        })
        .collect()
}

/// How often each row was ticked or unticked by these keys.
fn toggles(keys: &[Key], rows: usize) -> Vec<u32> {
    let (mut focus, mut counts) = (0_usize, vec![0_u32; rows]);
    for key in keys {
        let hit = match *key {
            Key::Up => {
                focus = focus.saturating_sub(1);
                None
            }
            Key::Down => {
                focus = (focus + 1).min(rows.saturating_sub(1));
                None
            }
            Key::Toggle => Some(focus),
            Key::Digit(d) if d >= 1 && usize::from(d) <= rows => {
                focus = usize::from(d) - 1;
                Some(focus)
            }
            Key::Digit(_) | Key::Enter | Key::Esc => None,
        };
        if let Some(count) = hit.and_then(|at| counts.get_mut(at)) {
            *count += 1;
        }
    }
    counts
}

#[test]
fn enter_answers_the_rows_ticked_an_odd_number_of_times_and_esc_none() {
    for rows in 1..=3 {
        for length in 0..=LONGEST {
            for n in 0..KEYS.len().pow(length) {
                let keys = sequence(n, length);
                let mut chooser = Chooser::new(list(rows));
                assert!(keys.iter().all(|key| chooser.press(*key).is_none()));
                let odd: Vec<String> = (toggles(&keys, rows).iter().enumerate())
                    .filter(|(_, count)| *count % 2 == 1)
                    .map(|(at, _)| format!("r{at}"))
                    .collect();
                let esc = chooser.clone().press(Key::Esc);
                assert_eq!(chooser.press(Key::Enter), Some(odd.clone()), "{keys:?}");
                assert_eq!(esc, Some(Vec::new()), "{keys:?}");
                let ticks = |key: &Key| matches!(key, Key::Toggle | Key::Digit(_));
                assert!(keys.iter().any(ticks) || odd.is_empty(), "{keys:?}");
            }
        }
    }
}
