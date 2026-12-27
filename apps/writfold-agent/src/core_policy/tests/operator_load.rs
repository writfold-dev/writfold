//! The operator's own load of a skill (#851).
use super::skills::with_skills;
use super::*;

fn skill_lines(policy: &CorePolicy) -> TestResult<usize> {
    let path = ledger::path(&policy.ws, &policy.session).ok_or("no ledger path")?;
    let text = std::fs::read_to_string(path)?;
    let digested = |line: &Value| line["kind"] == "skill" && line.to_string().contains("sha256:");
    Ok((text.lines())
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(digested)
        .count())
}

/// One load is one ledger line with the digest, and the rule that needs the
/// skill then passes with no refusal. A skill held at its bytes is not
/// loaded again, until a rewind may have taken it away. One that is not
/// declared once is refused and leaves nothing.
#[test]
fn the_operators_load_counts_as_a_load() -> TestResult {
    let (_dir, at) = with_skills("operator-load")?;
    std::fs::write(at.join(".writfold/skills/again.toml"), "not toml")?;
    let mut policy = CorePolicy::open(&at, &at, "s-load", Some(1_800_000_000))?;
    let started = policy.consult(Asked {
        site: Site::SessionStart,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    });
    assert_eq!(started.decision, Decision::Pass, "{}", started.reason);
    for id in ["nothing", "again"] {
        let why = policy.operator_load(id).err().unwrap_or_default();
        assert!(why.starts_with("not loaded: skill"), "{why}");
    }
    assert_eq!(skill_lines(&policy)?, 0);
    let text = policy.operator_load("notes")?;
    assert!(text.contains("Keep notes."), "{text}");
    assert_eq!(skill_lines(&policy)?, 1);
    let held = policy.operator_load("notes").err().unwrap_or_default();
    assert_eq!(held, "skill notes is already in the conversation");
    assert_eq!(skill_lines(&policy)?, 1);
    let read = call(1, "read", Kind::Read, "lib/b.rs");
    let passed = policy.consult(Asked {
        site: Site::PreTool,
        agent: AgentId::MAIN,
        call: Some(&read),
        outcome: None,
        said: None,
    });
    assert_eq!(passed.decision, Decision::Pass, "{}", passed.reason);
    policy.saw(&[writfold_harness::event::View::Rewound {
        agent: AgentId::MAIN,
        keep: 0,
    }]);
    policy.operator_load("notes")?;
    assert_eq!(skill_lines(&policy)?, 2);
    Ok(())
}

#[test]
fn the_lists_name_what_cannot_be_used_and_why() -> TestResult {
    let (_dir, at) = with_skills("operator-lists")?;
    std::fs::write(at.join(".writfold/skills/again.toml"), "not toml")?;
    std::fs::create_dir_all(at.join(".writfold/agents"))?;
    std::fs::write(at.join(".writfold/agents/bad.toml"), "not toml")?;
    std::fs::write(
        at.join(".writfold/agents/helper.toml"),
        "schema = \"writfold-agent-profile/2\"\nid = \"helper\"\ndescription = \"d\"\nfuel = 7\ninstructions = \"Help.\"\n",
    )?;
    let listed = crate::skills::Skills::open(&at, &at).listed();
    let rows: Vec<_> = (listed.iter())
        .map(|def| {
            (
                def.id.as_str(),
                def.off.is_some(),
                def.about.chars().count(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("again", true, 0),
            ("notes", false, 9),
            ("review", false, 9)
        ]
    );
    assert_eq!(listed[1].text, "Keep notes.\n");
    let agents = crate::profiles::listed(&at, &at);
    let rows: Vec<_> = (agents.iter())
        .map(|def| (def.id.as_str(), def.off.clone(), def.about.as_str()))
        .collect();
    let bad = "its file does not parse: cannot be spawned".to_owned();
    assert_eq!(
        rows,
        [
            ("bad", Some(bad), ""),
            ("helper", None, "no tools · 7 requests")
        ]
    );
    assert!(agents[1].text.contains("Help."));
    Ok(())
}
