//! A waiver a passing guard rule rested on: `plan.fresh`, `gates.met` and
//! `gate:<id>` disclose the waivers they accept (`!waived` in
//! `guard status`, a stderr line and a log entry from the hook) rather
//! than reading as an ordinary pass.
use crate::gate::statement::Summary;
use crate::gate::status::Judged;
use writfold_core::gate::Standing;

/// One waived gate a requirement was met by.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Waived {
    pub gate: String,
    /// `<reason>, by <who> at <when>`.
    pub text: String,
    /// The statement's KB-relative path.
    pub path: String,
}

/// The waiver a judged gate stands on, when it stands as waived.
pub fn of(judged: &Judged<'_>) -> Option<Waived> {
    from_statement(&judged.definition.id, judged.standing, &judged.statements)
}

/// Gate and delivery judgments keep the same statement evidence.
pub(crate) fn from_statement(
    id: &str,
    standing: Standing,
    statements: &Summary<'_>,
) -> Option<Waived> {
    if standing != Standing::Waived {
        return None;
    }
    let (filed, statement) = statements.waived?;
    Some(Waived {
        gate: id.to_owned(),
        text: format!(
            "{}, by {} at {}",
            statement.text, statement.by, statement.recorded
        ),
        path: filed.path.clone(),
    })
}
