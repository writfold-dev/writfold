//! What a block's head says, from a tool's or a source's name.

fn title(tool: &str) -> String {
    let mut letters = tool.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// A call's head: `Run(ls)`. A listing's subject is the engine's own form;
/// it is shown as the model gave it, `Search(paths: *)`.
pub(super) fn called(tool: &str, subject: &str) -> String {
    if tool == "compose" {
        let trimmed = subject.trim();
        if trimmed.ends_with(" look") || trimmed.ends_with(" looks") {
            return format!("Compose({trimmed})");
        }
        return "Compose(0 looks)".to_owned();
    }
    match subject
        .strip_prefix("--paths ")
        .filter(|_| tool == "search")
    {
        Some(paths) => format!("{}(paths: {paths})", title(tool)),
        None => format!("{}({subject})", title(tool)),
    }
}

/// A host block's head from an injection's source: `skill:rust` reads
/// `Skill(rust)`, `session-start` reads `Session(start)`.
pub(super) fn host_head(source: &str) -> String {
    let split = source.split_once(':').or_else(|| source.split_once('-'));
    match split {
        Some((kind, rest)) if !kind.is_empty() && !rest.is_empty() => {
            format!("{}({rest})", title(kind))
        }
        _ => title(source),
    }
}
