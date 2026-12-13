//! Stage 9 of the ontology journey (#358), split from the recipe test to keep
//! it within the size budgets.

/// Each stage-9 section and the lines it must hold.
const ROWS: [(&str, &[&str]); 12] = [
    (
        "stage 9, the worker",
        &["answer=prepared", "gate ticket-named [satisfied]"],
    ),
    (
        "stage 9, the trace",
        &[
            "includes skill:kb:verify-claims [resolved] declaration",
            "requires tool:kb:repo.read [resolved] declaration",
            "names-plan template:kb:claims-review [resolved] declaration",
            "owes gate:kb:ticket-named [resolved] declaration",
            "instance-of template-step:kb:claims-review/review [resolved] observation",
            "prepared-for agent:kb:reviewer [resolved] observation",
            "reports invocation:runs/",
            "standing=satisfied",
            "deliver:claims-report=attested ticket-named=satisfied",
        ],
    ),
    (
        "stage 9, the same snapshot",
        &[
            "closure as agent inspect: yes",
            "gate: deliver:claims-report [attested]",
            "gate ticket-named [satisfied]",
        ],
    ),
    (
        "stage 9, adverse: a grant",
        &[
            "grants tool:kb:git.diff scope=definitions answer=yes",
            "called tool:kb:git.diff scope=calls answer=unknown",
            "left: observed-calls [unread]",
        ],
    ),
    (
        "stage 9, adverse: a reported call",
        &[
            "reports scope=run answer=yes",
            "called tool:kb:git.diff scope=calls answer=unknown",
            "standing=open",
            "delivery 0/3 checks met",
        ],
    ),
    (
        "stage 9, adverse: a receipt about another subject",
        &[
            "scope=run answer=no",
            "gate ticket-named [open] mechanical no receipt in this run for other",
        ],
    ),
    (
        "stage 9, adverse: a stale definition",
        &[
            "the invocation used the skill as it is now: no",
            "invocation.bound [stale]",
            "the profile's closure moved",
        ],
    ),
    (
        "stage 9, adverse: a missing tool",
        &[
            "grants tool:kb:git.diff scope=definitions answer=unknown",
            "tool:*:git.diff [unresolved]",
            "tool:*:repo.read [ambiguous]",
            "# refused: no tool \"git.diff\" is defined",
            "is defined in both the KB root and the repository",
        ],
    ),
    (
        "stage 9, adverse: an incomplete root",
        &[
            "ask run:run-nope reflection scope=run answer=unknown",
            "left: no-such-repo [missing]",
            "ask agent:kb:reviewer needs scope=definitions answer=no",
        ],
    ),
    (
        "stage 9, done",
        &[
            "step claims-review#1/review [done]",
            "premise record:HBR-7 [resolved] observation",
            "reflection:runs/",
        ],
    ),
    (
        "stage 9, adverse: a stale premise",
        &[
            "the step pinned the ticket as it is now: no",
            "premise: HBR-7 [moved]",
        ],
    ),
    (
        "stage 9, replay",
        &[
            "rebuilt index, same view: yes",
            "fresh clone, same view: yes",
        ],
    ),
];

/// Stage 9 (#358): the fake worker traced through the execution view, the
/// view beside agent inspect, plan status and gate status, and each row of
/// the adverse matrix with its asserted outcome.
pub fn stage_nine(section: &dyn Fn(&str) -> String) {
    let rows = ROWS;
    for (title, wants) in rows {
        let s = section(title);
        for want in wants {
            assert!(s.contains(want), "{title}: want {want:?}\n{s}");
        }
    }
    // A grant, a report or a missing root never reads as a "no" or as checked.
    for title in [
        "stage 9, adverse: a grant",
        "stage 9, adverse: a missing tool",
    ] {
        assert!(!section(title).contains("answer=no"), "{title}");
    }
    let reported = section("stage 9, adverse: a reported call");
    assert!(!reported.contains("standing=satisfied"), "{reported}");
    let incomplete = section("stage 9, adverse: an incomplete root");
    assert!(
        !incomplete.contains("reflection scope=run answer=no"),
        "{incomplete}"
    );
}
