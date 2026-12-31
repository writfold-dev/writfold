//! `send:<provider>` persistence in `[[hold]] in = "<tree>"` (#1124, #1125).
use super::{insert_scope, valid_word};
use writfold_harness::standings::{ScopeKind, StatementTable};

/// `text` with `send:<provider>` kept under `[[hold]]` with `in = "<tree>"`
/// so this project's content may be sent to `provider` in future sessions (#1124, #1125).
pub fn keep_send(text: &str, tree: &str, provider: &str) -> Result<String, String> {
    let provider = provider.to_ascii_lowercase();
    let scope = format!("send:{provider}");
    let held = |text: &str| -> Result<bool, String> {
        let said = crate::roots::parse(text)?;
        Ok(said.statements.iter().any(|b| {
            b.table == StatementTable::Hold
                && b.in_tree.as_ref().is_some_and(|(t, _)| t == tree)
                && b.scopes.iter().any(|s| {
                    s.kind == ScopeKind::Send
                        && s.target
                            .as_deref()
                            .is_some_and(|t| t.eq_ignore_ascii_case(&provider))
                })
        }))
    };
    if held(text)? {
        return Ok(text.to_owned());
    }
    valid_word(tree)?;
    valid_word(&provider)?;
    if provider.contains(char::is_whitespace) || provider.contains('#') {
        return Err(format!("{provider:?} cannot be written in the file"));
    }
    let out = insert_scope(text, Some(tree), &scope)?;
    if held(&out)? {
        Ok(out)
    } else {
        Err("the change did not take: edit the file by hand".to_owned())
    }
}
