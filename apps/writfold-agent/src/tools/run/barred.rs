//! The words of a refused `run`.
use writfold_core::native::run::Barred;

/// The next rung, said in the refusal: a call never widens by itself, and
/// the operator's approval of the exact call is what a rung above standing
/// needs; without it a rung is refused with the way to ask.
pub(super) fn said(why: Barred) -> String {
    let wait = "it needs the operator's approval of this exact call";
    match why {
        Barred::ReadOnly => "refused: a read-only worker runs no command".into(),
        Barred::NoShell => "refused: this agent holds no shell grant".into(),
        Barred::Write => format!("refused: the command asked to write and this agent holds no write grant; {wait}\nnext: run it without \"write\", or tell the operator which command to run"),
        Barred::Network => format!("refused: the command asked for the network and this agent holds no network grant; {wait}\nnext: run it without \"network\", or tell the operator which command to run"),
        Barred::Folder => format!("refused: the call names folders beyond the work tree; {wait}\nnext: run it inside the work tree, or tell the operator which folders it needs"),
        Barred::Outside => format!("refused: the call asked to run outside the sandbox; {wait}\nnext: run it inside the sandbox, or tell the operator which command to run"),
        Barred::Uncontained => "refused: containment (bubblewrap with user namespaces) is not available here, and a command runs uncontained only when the call asks for \"outside\" and the operator approves it\nnext: ask with \"outside\": true and a \"why\", which needs the operator's approval".into(),
    }
}
