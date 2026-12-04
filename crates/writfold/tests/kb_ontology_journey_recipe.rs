//! The knowledge, plan and improvement journey (#286) run as published in
//! `docs/guide/recipes/ontology-journey.sh`, on the built binary: a vocabulary
//! of services, databases and teams; records that fit, do not fit and cannot
//! be told; a plan step that relies on a ticket (a premise, pinned when the
//! step is done, #335); guarded retirement with fresh, failed, stale and wrong-subject
//! evidence and a declared on-record exception; a reflection and a reviewed
//! change to a constraint; each input drifting on its own, the premise among
//! them; a gate that declares a premise, each of its bindings moved in turn
//! (stage 3, #326); a moved premise adopted on the record, its done event and
//! receipt kept byte for byte, its gate stale until checked again (stage 5,
//! #327); the standards fixture's native verdicts (stage 7, #329); the same
//! judgments, pins and witnesses from a rebuilt index, a fresh clone and an
//! earlier commit (stage 8); and a fake worker traced through the execution
//! view with its adverse rows, and what that does not show (stage 9, #358).
use std::path::Path;
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Each section of the recipe and a line it must hold.
const CASES: [(&str, &str); 53] = [
    (
        "setup",
        "# coverage=complete files=12 clean=12 invalid=0 errors=0",
    ),
    ("valid knowledge", "vocabulary=conforms judged=10 fits=10"),
    ("invalid", "kind \"queue\" is not declared"),
    (
        "invalid",
        "takes an integer from 12 to 17, and this asset has \"15\"",
    ),
    (
        "invalid",
        "takes an integer from 12 to 17, and this asset has 18",
    ),
    ("incomplete", "kind postgres-database requires pg_version"),
    (
        "incomplete",
        "owned-by takes one per postgres-database; harbor-orders has none",
    ),
    (
        "incomplete",
        "harbor-api already has team-harbor, so linking team-dock would make 2",
    ),
    ("a graph that conforms", "vocabulary=unknown"),
    ("a graph that conforms", "!vocab=untyped"),
    ("a graph that conforms", "answer=unknown reason=undecided"),
    ("witnesses", "via: postgres-database is a database"),
    ("witnesses", "field: kind=postgres-database"),
    ("witnesses", "\"kind\": \"postgres-database\""),
    ("the plan", "summary=incomplete"),
    (
        "premises",
        "Relying on ⟦cite kind=vocab id=lifecycle:workload#edge:deprecated->retired",
    ),
    ("premises", "ticket HBR-7 [todo] Retire the harbor estate"),
    ("step 1", "gate vocabulary [satisfied]"),
    ("step 1", "step retire#1/check [done]"),
    ("retirement refused", "no receipt of this run is about it"),
    (
        "evidence that fails",
        "gate decommission [fail] mechanical fail exit=2 record=harbor-ledger@",
    ),
    (
        "evidence that fails",
        "via: harbor-api depends-on harbor-ledger",
    ),
    ("evidence that fails", "its newest receipt failed"),
    (
        "evidence about another record",
        "[pass] mechanical pass exit=0 record=harbor-api@",
    ),
    (
        "evidence about another record",
        "of harbor-reports needs gate decommission passed for it: no receipt",
    ),
    (
        "evidence that went stale",
        "its receipt is about other bytes of the record, another definition or other content in scope",
    ),
    ("evidence that went stale", "asset harbor-reports [retired]"),
    ("fresh evidence", "asset harbor-api [retired]"),
    ("fresh evidence", "asset harbor-ledger [retired]"),
    (
        "an edge that is not clean",
        "active -> retired is taken only on the record",
    ),
    (
        "an edge that is not clean",
        "lifecycle: active -> retired on the record: never used",
    ),
    ("an edge that is not clean", "\"by\": \"owner\""),
    ("a hand edit across a gated edge", "!vocab=off-table"),
    ("step 2 done", "step retire#1/retire [done] no gates"),
    ("step 2 done", "premise: HBR-7 [held]"),
    ("step 2 done", "\"record\": \"HBR-7\""),
    ("step 2 done", "pinned blob is the ticket file now: yes"),
    (
        "drift, premise",
        "why: no longer holds: premise HBR-7 [moved]",
    ),
    ("reflection", "gate reflected [satisfied]"),
    ("reflection", "step retire#1/reflect [done]"),
    (
        "a reviewed change to a constraint",
        "postgres-database.toml [modified] config",
    ),
    (
        "a reviewed change to a constraint",
        "takes an integer from 15 to 17, and this asset has 14",
    ),
    ("after the change", "old receipt unchanged: yes"),
    ("after the change", "gate vocabulary [failed]"),
    ("after the change", "[changed] at"),
    ("stage 3, gate premises", "\"record\": \"HBR-7\""),
    (
        "stage 3, gate premises",
        "pinned blob is the ticket file now: yes",
    ),
    ("a checker that cannot run", "gate external [unknown]"),
    ("replay", "rebuilt index, same judgments: yes"),
    ("replay", "fresh clone, same judgments: yes"),
    ("replay", "recorded then: yes"),
    ("replay", "then: vocabulary=conforms"),
    ("replay", "now:  vocabulary=misfit"),
];

/// The `identity:` line of a drift section.
fn identity(section: &str) -> String {
    section
        .lines()
        .find(|l| l.trim_start().starts_with("identity:"))
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn the_journey_runs_on_the_built_binary_and_each_input_drifts_on_its_own() -> Result {
    let dir =
        std::env::temp_dir().join(format!("writfold-ontology-journey-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.with_extension("bin");
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("sh")
        .arg(root.join("docs/guide/recipes/ontology-journey.sh"))
        .arg(&dir)
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_SESSION")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&bin);
    assert!(out.status.success(), "{text}");
    let section = |title: &str| -> String {
        text.split("\n## ")
            .find(|s| s.starts_with(title))
            .unwrap_or_default()
            .to_owned()
    };
    for (title, want) in CASES {
        let s = section(title);
        assert!(s.contains(want), "{title}: want {want:?}\n{s}");
    }
    // A graph that parses is not admission when part of it did not read.
    assert!(!section("a graph that conforms").contains("vocabulary=conforms"));
    assert!(!section("a graph that conforms").contains("expect=holds"));
    // The failing and the wrong-subject passes never let the database go.
    assert!(!section("evidence that fails").contains("asset harbor-ledger [retired]"));
    assert!(!section("evidence about another record").contains("[retired]"));
    // An unrunnable checker is unknown, never satisfied.
    assert!(!section("a checker that cannot run").contains("[satisfied]"));
    drift_moves_only_its_own(&section);
    gate_premise_bindings(&section);
    adoption_is_not_a_check(&section);
    fixture_and_replay(&section);
    stage_nine(&section);
    Ok(())
}

/// Stage 5 (#327): status reads adopt nothing; every wrong target is
/// refused with nothing written; the adoption names both revisions, keeps
/// the done event and the receipt byte for byte, and leaves the gate stale
/// until a separate fresh check.
fn adoption_is_not_a_check(section: &dyn Fn(&str) -> String) {
    let moved = section("stage 5, the ticket is edited");
    assert!(
        moved.contains("why: no longer holds: ticketed [stale], premise HBR-7 [moved]"),
        "{moved}"
    );
    assert!(
        moved.contains("adoption files after two status reads: 0"),
        "{moved}"
    );
    let refused = section("stage 5, adoption refused");
    for want in [
        "review the record as it is now and name that revision; nothing written",
        "ticket#1/close is not done",
        "recorded no premise HBR-8 (it recorded: HBR-7)",
        "ticket#1/nope is not a step of run",
        "plan repin --premise needs --step PATH, --premise ID and --revision REV",
        "adoption files after the refusals: 0",
    ] {
        assert!(refused.contains(want), "want {want:?}\n{refused}");
    }
    let adopted = section("stage 5, the adoption");
    for want in [
        "\"schema\": \"writfold-plan-adoption/1\"",
        "from is the revision the done event recorded: yes",
        "to is the ticket file now: yes",
        "done event unchanged: yes",
        "first receipt unchanged: yes",
        "premise: HBR-7 [adopted] recorded",
        "why: no longer holds: ticketed [stale] (done stays done",
    ] {
        assert!(adopted.contains(want), "want {want:?}\n{adopted}");
    }
    let fresh = section("stage 5, a fresh check");
    assert!(
        fresh.contains("gate ticketed [satisfied] mechanical pass"),
        "{fresh}"
    );
    assert!(
        fresh.contains("step ticket#1/check [done] ticketed [satisfied]"),
        "{fresh}"
    );
    assert!(!fresh.contains("!stale"), "{fresh}");
    assert!(fresh.contains("done event unchanged: yes"), "{fresh}");
    assert!(fresh.contains("first receipt unchanged: yes"), "{fresh}");
}

/// Stage 7 (#329): every replayed case's native verdict is the expected
/// one and the divergences stay; stage 8: the adoption reads the same from
/// a fresh clone; stage 9 says what is not exercised.
fn fixture_and_replay(section: &dyn Fn(&str) -> String) {
    let fixture = section("stage 7, the standards fixture");
    assert!(
        fixture
            .contains("cases replayed: 28, native verdicts as expected: 28, kept divergences: 9"),
        "{fixture}"
    );
    for want in [
        "c04-relationship-file-unread       native unknown",
        "c05-no-record                      native unknown",
        "m15-receipt-for-another-record     native refused",
    ] {
        assert!(fixture.contains(want), "want {want:?}\n{fixture}");
    }
    let replay = section("replay");
    assert!(
        replay.contains("the adoption and its pins in the clone: 1"),
        "{replay}"
    );
    let not = section("stage 9, what this does not show");
    assert!(
        not.contains("not exercised: whether the worker called any tool"),
        "{not}"
    );
    assert!(not.contains("never whether a model"), "{not}");
}

/// Stage 9 (#358): the fake worker traced through the execution view, the
/// view beside agent inspect, plan status and gate status, and each row of
/// the adverse matrix with its asserted outcome.
fn stage_nine(section: &dyn Fn(&str) -> String) {
    let rows: [(&str, &[&str]); 12] = [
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

/// Stage 3 (#326): each binding of a gate with a premise moves on its own,
/// the receipt reads stale (or, for another subject, absent) naming why,
/// the premise is held unless its record moved, and the receipt's bytes
/// never change.
fn gate_premise_bindings(section: &dyn Fn(&str) -> String) {
    let none = section("stage 3, none");
    assert!(none.contains("gate ticketed [satisfied]"), "{none}");
    assert!(none.contains("premise: HBR-7 [held]"), "{none}");
    let cases = [
        (
            "stage 3, premise set",
            "why: the definition changed since this receipt",
        ),
        (
            "stage 3, record bytes",
            "why: no longer holds: premise HBR-7 [moved]",
        ),
        (
            "stage 3, gate definition",
            "why: the definition changed since this receipt",
        ),
        (
            "stage 3, checker input",
            "why: changed in scope: inventory/assets/harbor-spare.json",
        ),
        ("stage 3, subject", "gate ticketed [open]"),
    ];
    for (title, want) in cases {
        let s = section(title);
        assert!(s.contains(want), "{title}: want {want:?}\n{s}");
        assert!(s.contains("receipt unchanged: yes"), "{title}\n{s}");
        // Only the record's own drift moves the premise (the rerun after it
        // holds again); another subject has no receipt to show one.
        match title {
            "stage 3, record bytes" => {}
            "stage 3, subject" => assert!(!s.contains("premise:"), "{s}"),
            _ => assert!(s.contains("premise: HBR-7 [held]"), "{title}\n{s}"),
        }
    }
    let set = section("stage 3, premise set");
    assert!(set.contains("premise: HBR-8 [not recorded]"), "{set}");
    let bytes = section("stage 3, record bytes");
    assert!(bytes.contains("premise: HBR-7 [moved] recorded"), "{bytes}");
    // Running it again rebinds: a new receipt, current, the old one kept.
    assert!(bytes.contains("gate ticketed [satisfied]"), "{bytes}");
}

/// Drift: the vocabulary moves the vocabulary's identity and its citation; a
/// record or a gate definition moves the receipt and nothing else; a premise
/// moves only the step that pinned it (#335).
fn drift_moves_only_its_own(section: &dyn Fn(&str) -> String) {
    let none = section("drift, none");
    assert!(none.contains("receipt: [met]"), "{none}");
    let vocabulary = section("drift, vocabulary");
    assert!(
        vocabulary.contains("cite kind:service [changed]"),
        "{vocabulary}"
    );
    assert!(vocabulary.contains("receipt: [open]"), "{vocabulary}");
    assert_ne!(identity(&vocabulary), identity(&none));
    for title in ["drift, source record", "drift, gate definition"] {
        let s = section(title);
        assert!(s.contains("receipt: [open]"), "{title}\n{s}");
        assert!(!s.contains("cite kind:service"), "{title}\n{s}");
        assert!(s.contains("citations checked=4 stale=1"), "{title}\n{s}");
        assert_eq!(identity(&s), identity(&none), "{title}");
    }
    // A premise moves only with its record: every other drift holds it, and
    // the premise drift moves nothing but the step it pins (#335).
    for title in [
        "drift, none",
        "drift, vocabulary",
        "drift, source record",
        "drift, gate definition",
    ] {
        let s = section(title);
        assert!(s.contains("premise: HBR-7 [held]"), "{title}\n{s}");
        assert!(!s.contains("!stale"), "{title}\n{s}");
    }
    let premise = section("drift, premise");
    assert!(premise.contains("receipt: [met]"), "{premise}");
    assert!(premise.contains("citations checked=4 stale=1"), "{premise}");
    assert!(!premise.contains("cite kind:service"), "{premise}");
    assert_eq!(identity(&premise), identity(&none));
    assert!(
        premise.contains("step: retire#1/retire [done] !stale"),
        "{premise}"
    );
    assert!(premise.contains("premise: HBR-7 [moved]"), "{premise}");
    // Done stays done: the plan is complete, and stale, not rewound.
    assert!(
        premise.contains("plan complete-stale 3 steps: 3 passed"),
        "{premise}"
    );
}
