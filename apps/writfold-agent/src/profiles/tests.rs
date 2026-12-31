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
    assert!(asks.contains(&Act::Read) && asks.contains(&Act::Run));
    assert!(
        !asks.contains(&Act::Write)
            && !asks.contains(&Act::Reach)
            && !asks.contains(&Act::Spawn)
            && !asks.contains(&Act::Plan)
    );
    let none = asks_of(&[]);
    assert!(none.is_empty());
}

fn kb_with(name: &str, schema: &str) -> Result<writfold_runtime::testdir::Dir, String> {
    let kb = writfold_runtime::testdir::Dir::new(&format!("formats-{name}"))
        .map_err(|e| e.to_string())?;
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
    let kb = kb_with("known", "writfold-agent-profile/2")?;
    let known = declared(&kb, &kb);
    assert_eq!(
        known.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["reviewer"]
    );
    let kb = kb_with("newer", &format!("writfold-agent-profile/{}", 9))?;
    let newer = declared(&kb, &kb);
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

/// The KB's list of effects `askable` may name is the harness's own.
#[test]
fn the_kbs_askable_effects_are_the_harnesss_effects() {
    let all = writfold_harness::profile::acts_named(writfold_kb::agents::manifest::EFFECTS);
    let named = all
        .as_deref()
        .map(writfold_harness::profile::effect_names)
        .unwrap_or_default();
    assert_eq!(named.len(), writfold_kb::agents::manifest::EFFECTS.len());
    let mut theirs: Vec<&str> = writfold_kb::agents::manifest::EFFECTS.to_vec();
    let mut ours = named;
    theirs.sort_unstable();
    ours.sort_unstable();
    assert_eq!(theirs, ours);
}

#[test]
fn a_profiles_askable_reaches_the_engines_profile() -> Result<(), String> {
    let kb = kb_with("askable", "writfold-agent-profile/2")?;
    let path = kb.join(".writfold/agents/reviewer.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    std::fs::write(
        &path,
        text.replace("tools = []", "tools = []\naskable = [\"network\"]"),
    )
    .map_err(|e| e.to_string())?;
    let found = declared(&kb, &kb);
    let asked = found
        .first()
        .and_then(|p| p.askable.as_deref())
        .ok_or("no askable")?;
    assert_eq!(writfold_harness::profile::effect_names(asked), ["network"]);
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    assert_eq!(
        declared(&kb, &kb).first().map(|p| p.askable.as_ref()),
        Some(None)
    );
    Ok(())
}

/// A KB's profile through the whole path: declared from the file, told to the
/// engine, and a spawn of it (naming `named`) is a child with the effects
/// it may ask for.
fn child_may_ask(extra: &str, named: &str, tag: &str) -> Result<Vec<&'static str>, String> {
    use writfold_harness::{
        drive::{Driver, Ports},
        engine::Engine,
        event::Event,
        id::AgentId,
        mock::{MemoryJournal, MockPolicy, MockTools, ScriptedModel},
        port::ModelStep,
        tool::Kind,
    };
    let kb = kb_with(tag, "writfold-agent-profile/2")?;
    let path = kb.join(".writfold/agents/reviewer.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    std::fs::write(
        &path,
        text.replace("tools = []", &format!("tools = []\n{extra}")),
    )
    .map_err(|e| e.to_string())?;
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![vec![ModelStep::Call {
            tool: "spawn".into(),
            kind: Kind::Spawn,
            subject: "reviewer".into(),
            args: format!(r#"{{"task": "look", "askable": {named}}}"#),
        }]],
    );
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let tools = MockTools { tools: vec![] };
    let mut driver = Driver::default();
    driver.push(Event::Profiles(declared(&kb, &kb)));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    driver.settle(&mut engine, &mut ports, 200);
    let asked = engine
        .askable_of(AgentId(1))
        .ok_or("no child was started")?;
    Ok(writfold_harness::profile::effect_names(asked))
}

#[test]
fn a_profile_spawned_child_is_askable_by_its_profile_met_with_the_spawn() -> Result<(), String> {
    let both = child_may_ask(
        "askable = [\"ask\", \"network\"]",
        r#"["ask", "write"]"#,
        "ask-both",
    )?;
    assert_eq!(both, ["ask"], "the spawn narrowed the profile's list");
    let kept = child_may_ask("askable = [\"ask\", \"network\"]", "[]", "ask-kept")?;
    assert_eq!(
        kept,
        ["network", "ask"],
        "no list in the spawn leaves the profile's"
    );
    let widened = child_may_ask("askable = [\"network\"]", r#"["ask"]"#, "ask-widened")?;
    assert!(
        widened.is_empty(),
        "a spawn widened its profile: {widened:?}"
    );
    let nothing = child_may_ask("askable = []", r#"["ask"]"#, "ask-none")?;
    assert!(nothing.is_empty(), "{nothing:?}");
    let silent = child_may_ask("", r#"["ask"]"#, "ask-silent")?;
    assert_eq!(silent, ["ask"], "no key: the spawn's list stands");
    Ok(())
}

/// #915: a profile in the repository, with none in the KB, is found where
/// `kb lint` finds it.
#[test]
fn a_repositorys_profile_is_declared_as_lint_reads_it() -> Result<(), String> {
    let kb = kb_with("empty-kb", "writfold-agent-profile/2")?;
    std::fs::remove_dir_all(kb.join(".writfold/agents")).map_err(|e| e.to_string())?;
    let repo = kb_with("repo", "writfold-agent-profile/2")?;
    let below = repo.join("src");
    let assets = kb.join("inventory/assets");
    for dir in [repo.join(".git"), below.clone(), assets] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let ids = |found: Vec<Profile>| found.into_iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(ids(declared(&kb, &below)), ["reviewer"]);
    assert!(declared(&kb, &kb).is_empty());
    let listed = listed(&kb, &below);
    let row = listed.first().ok_or("nothing is listed")?;
    assert_eq!(
        (row.id.as_str(), row.says.as_str()),
        ("reviewer", "Reviews.")
    );
    assert!(
        row.off.is_none() && row.text.contains("id = \"reviewer\""),
        "{row:?}"
    );
    let out = writfold_app::kb::main(
        &[
            "agent".to_owned(),
            "inspect".to_owned(),
            "reviewer".to_owned(),
            "--kb".to_owned(),
            kb.path().display().to_string(),
        ],
        below,
    );
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
    Ok(())
}
