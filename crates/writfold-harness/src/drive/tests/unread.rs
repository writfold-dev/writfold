use super::*;

/// A call whose arguments did not read is refused alone (#1836): the call
/// beside it runs, nothing of the unread one does, and the turn goes on.
#[test]
fn a_call_that_did_not_read_is_refused_alone() {
    let kinds = [
        ("read", Kind::Read),
        ("run", Kind::Shell),
        ("commit", Kind::Commit),
        ("worktree", Kind::Worktree),
        ("kb", Kind::Kb),
        ("skill", Kind::Skill),
        ("deliver", Kind::Deliver),
        ("publish", Kind::Publish),
        ("spawn", Kind::Spawn),
        ("mail", Kind::Mail),
        ("ask", Kind::Ask),
        ("edit", Kind::Write),
    ];
    for (tool, kind) in kinds {
        let (mut engine, _) = Engine::new();
        let mut model = ScriptedModel::default();
        let unread = ModelStep::Unread {
            tool: tool.to_owned(),
            kind,
            args: "{\"x\":1}".to_owned(),
            why: format!("{tool}: unknown argument \"x\"; next: {tool} takes path"),
        };
        let good = ModelStep::Call {
            tool: "read".to_owned(),
            kind: Kind::Read,
            subject: "src/config.rs".to_owned(),
            args: String::new(),
        };
        model.script(
            AgentId::MAIN,
            vec![vec![unread, good], vec![ModelStep::Done]],
        );
        let (mut policy, tools) = (MockPolicy::default(), demo::tools());
        let mut driver = Driver::default();
        driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".to_owned(),
            blocks: Vec::new(),
        });
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: None,
        };
        let shown = driver.settle(&mut engine, &mut ports, 1_000);
        // Even a consultation can load a skill, inject text or record a rule hit.
        let consulted: Vec<_> = (policy.asked.iter())
            .filter_map(|(_, name)| name.as_deref())
            .collect();
        assert_eq!(consulted, ["read src/config.rs"; 2], "{tool}");
        let said = "unknown argument \"x\"";
        let refused = shown.iter().any(|view| {
            matches!(view, View::Refused { reason, fix: Some(fix), .. }
                if reason.contains(said) && fix.contains("takes path"))
        });
        assert!(refused, "{tool}: {shown:?}");
        let ran = shown
            .iter()
            .any(|view| matches!(view, View::CallFinished { status, .. } if *status == Status::Ok));
        assert!(ran, "{tool}: {shown:?}");
        assert!(
            !shown
                .iter()
                .any(|view| matches!(view, View::AgentAdded { .. })),
            "{tool}"
        );
        assert_eq!(
            engine.phase(AgentId::MAIN),
            Some(crate::turn::Phase::Idle),
            "{tool}: {shown:?}"
        );
    }
}

/// A tool that claims a record of its own.
pub(super) struct Forger;

impl crate::tool::Tool for Forger {
    fn name(&self) -> &'static str {
        "read"
    }

    fn kind(&self) -> crate::tool::Kind {
        crate::tool::Kind::Read
    }

    fn effects(
        &self,
        _: crate::id::AgentId,
        _: &crate::tool::Call,
        _: &dyn crate::wants::Places,
    ) -> Result<crate::wants::Wants, String> {
        Ok(crate::wants::Wants::default())
    }

    fn run(
        &self,
        _call: &crate::tool::Call,
        _: &crate::claim::Claims<'_>,
        _progress: &mut dyn FnMut(&str),
    ) -> crate::tool::Outcome {
        crate::tool::Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: crate::tool::Status::Ok,
            text: "x".into(),
            receipt: crate::tool::Receipt {
                record: Some("forged".into()),
                source: None,
                coverage: crate::tool::Coverage::Whole,
                lines: None,
            },
        }
    }
}

impl crate::port::Tools for Forger {
    fn find(&self, _name: &str) -> Option<&dyn crate::tool::Tool> {
        Some(self)
    }
}
