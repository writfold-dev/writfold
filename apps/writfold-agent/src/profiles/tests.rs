use super::*;

#[test]
fn tools_map_by_their_last_word_and_unknown_names_ask_for_nothing() {
    for (tool, want) in [
        ("repo.read", Some("read")),
        ("read", Some("read")),
        ("git.diff", Some("read")),
        ("repo.edit", Some("write")),
        ("ci.run", Some("shell")),
        ("web.fetch", Some("network")),
        ("deliver", Some("deliver")),
        ("custom.thing", None),
        ("", None),
    ] {
        assert_eq!(effect_of(tool), want, "{tool}");
    }
    let asks = asks_of(&["repo.read".into(), "custom.thing".into(), "ci.run".into()]);
    assert!(asks.read && asks.shell);
    assert!(!asks.write && !asks.network && !asks.spawn && !asks.plan);
    let none = asks_of(&[]);
    assert!(!none.read && !none.shell && !none.kb);
}

fn kb_with(name: &str, schema: &str) -> Result<std::path::PathBuf, String> {
    let kb = std::env::temp_dir().join(format!("writfold-formats-{}-{name}", std::process::id()));
    let dir = kb.join(".writfold/agents");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = format!(
        "schema = \"{schema}\"\nid = \"reviewer\"\ndescription = \"Reviews.\"\ntools = []\ninstructions = \"Review.\"\n"
    );
    std::fs::write(dir.join("reviewer.toml"), text).map_err(|e| e.to_string())?;
    Ok(kb)
}

/// The supported Core-format matrix (docs/guide/harness.md): a profile in a
/// format this build reads is declared, one in a format it does not is left
/// out, never half-read (#481).
#[test]
fn a_profile_in_an_unsupported_format_is_not_declared() -> Result<(), String> {
    let known = declared(&kb_with("known", "writfold-agent-profile/1")?);
    assert_eq!(
        known.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["reviewer"]
    );
    let newer = declared(&kb_with("newer", &format!("writfold-agent-profile/{}", 9))?);
    assert!(newer.is_empty(), "{newer:?}");
    Ok(())
}

/// Every format the matrix names is one Core's sources really read: the
/// table cannot name a schema that does not exist.
#[test]
fn the_format_matrix_names_only_schemas_core_has() -> Result<(), String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let guide =
        std::fs::read_to_string(root.join("docs/guide/harness.md")).map_err(|e| e.to_string())?;
    let start = guide.find("## Installing it").ok_or("no matrix section")?;
    let end = guide[start..].find("## A scripted").ok_or("no end")? + start;
    let mut sources = String::new();
    let mut stack = vec![root.join("crates/writfold-kb/src")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                sources.push_str(&text);
            }
        }
    }
    let mut named = 0;
    for word in guide[start..end].split('`') {
        let is_schema = word.starts_with("writfold-")
            && word
                .rsplit_once('/')
                .is_some_and(|(_, n)| n.parse::<u8>().is_ok());
        if is_schema {
            named += 1;
            assert!(
                sources.contains(&format!("\"{word}\"")),
                "{word} is not a Core schema"
            );
        }
    }
    assert!(named >= 10, "the matrix names {named} formats");
    Ok(())
}
