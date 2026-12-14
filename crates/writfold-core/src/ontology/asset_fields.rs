//! May these extra keys be merged into an asset? This does not check
//! their values or admit the pending record (#419).
use super::search::count_id;

/// A kind or diagnostics failure, or the zero-based argument at fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Unresolved,
    Unchecked,
    Invalid,
    Protected(usize),
    Duplicate(usize),
    Undeclared(usize),
}

/// `listed`, `matches` at the deciding scope and `rooted` describe kind
/// resolution. `errors` counts errors only after checking the whole chain.
/// Intern all keys together by exact name, keeping every supplied occurrence
/// in argument order and every declaration, including inherited repeats.
pub fn field_problem(
    listed: bool,
    matches: usize,
    rooted: bool,
    errors: Option<usize>,
    supplied: &[usize],
    protected: &[usize],
    declared: &[usize],
) -> Option<Problem> {
    if supplied.is_empty() {
        return None;
    }
    if !listed || matches != 1 || !rooted {
        return Some(Problem::Unresolved);
    }
    match errors {
        None => return Some(Problem::Unchecked),
        Some(0) => (),
        Some(_) => return Some(Problem::Invalid),
    }
    let mut i = 0;
    while i < supplied.len() {
        let key = supplied[i];
        if count_id(protected, key) > 0 {
            return Some(Problem::Protected(i));
        }
        if count_id(supplied, key) > 1 {
            return Some(Problem::Duplicate(i));
        }
        if count_id(declared, key) == 0 {
            return Some(Problem::Undeclared(i));
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests;
