//! `context|impact … --rel R[,R]` (#312): the walk of the inner verb,
//! following only the named relations. A relation is matched by its exact
//! name; subrelations are not applicable.
use crate::Verb;
use crate::emit::Answer;
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::verbs::{context, impact};

/// The inner verb's answer, its verb name and frame arguments.
pub fn answer(
    session: &Session<'_>,
    rels: &[String],
    verb: &Verb,
) -> Result<(Answer, &'static str, Vec<String>)> {
    match verb {
        Verb::Context { target, depth } => {
            let args = vec![
                target.clone(),
                format!("depth={depth}"),
                format!("rel={}", rels.join(",")),
            ];
            let mut found = context::context(session, target, (*depth, rels))?;
            crate::proposal::search::append_context(session, target, &mut found);
            Ok((found, "context", args))
        }
        Verb::Impact {
            target,
            depth,
            direction,
            inferred,
            manifest,
        } => impact::answer(
            session,
            target,
            (*depth, *direction, *inferred),
            (manifest.as_deref(), rels),
        ),
        _ => Err(KbError::Usage("--rel applies to context and impact".into())),
    }
}
