//! What a `web` fetch may do (#677, `proofs/Calculus/Web.lean`). The host
//! reads the operator's and the project's allowlists and names each origin
//! by a number that is the same for the same origin and for no other (an
//! interned id); these kernels decide from that.
//!
//! Laws (each a theorem in `Calculus.Web`, linked by `*_implements`):
//! - `allowed_iff`, `allowed_never_widens`, `project_only_narrows`,
//!   `no_operator_no_web`: an origin may be fetched exactly when the
//!   operator lists it and the project, if it lists any, lists it too. A
//!   project file can remove an origin and never add one; with no operator
//!   list there is no web.
//! - `covers_iff`, `covers_other_origin`: a held approval for an origin
//!   covers a call exactly when the call is to that same origin.
//! - `web_never_saw`: a web result never meets a `saw:` requirement.

/// Whether an origin may be fetched. `in_operator`: the operator's list holds
/// it (false with no list). `in_project`: `None` when the project names no
/// list, otherwise whether its list holds the origin.
pub fn allowed(in_operator: bool, in_project: Option<bool>) -> bool {
    match in_project {
        Some(held) => in_operator && held,
        None => in_operator,
    }
}

/// Whether an approval held for the origin `held` covers a fetch from the
/// origin `call`: only the same origin, never a neighbour or a prefix.
pub fn covers(held: u64, call: u64) -> bool {
    held == call
}

/// Whether a web result witnesses a `saw:` requirement. It never does.
pub fn saw(_recorded: bool, _whole: bool) -> bool {
    false
}

#[cfg(test)]
mod tests;
