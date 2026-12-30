use super::{IdClaim, Kind, claims_before, classify, id_owner};

#[test]
fn classification() {
    let cases = [
        ("inventory/assets/ledger-api.json", Some(Kind::Asset)),
        ("inventory/assets/notes.md", None),
        (
            "inventory/relationships/a__b__c.json",
            Some(Kind::Relationship),
        ),
        ("inventory/dossiers/ledger-api.md", Some(Kind::Dossier)),
        ("inventory/cursors/x.json", None),
        (
            "proposals/decision/2026-01-02-x/proposal.md",
            Some(Kind::Proposal),
        ),
        ("proposals/decision/2026-01-02-x.md", Some(Kind::Proposal)),
        (
            "proposals/decision/2026-01-02-x/research/a.md",
            Some(Kind::Doc),
        ),
        ("ktlo/2026/abc-12-x.md", Some(Kind::Ticket)),
        (
            "investigations/2026/2026-01-02-x/README.md",
            Some(Kind::Investigation),
        ),
        (
            "investigations/2026/2026-01-02-x/evidence/e.md",
            Some(Kind::Doc),
        ),
        ("signatures/slow-fsync.md", Some(Kind::Signature)),
        ("runbooks/ops/restart.md", Some(Kind::Runbook)),
        ("runs/run-x/manifest.json", Some(Kind::Run)),
        ("runs/run-x/checkpoint.md", Some(Kind::Checkpoint)),
        (
            "runs/run-x/checkpoints/20261229T000000Z-a1b2c3.md",
            Some(Kind::Checkpoint),
        ),
        ("runs/run-x/receipts/1.json", None),
        (
            "runs/2026-12/run-20261229T000000Z-a1b2c3/manifest.json",
            Some(Kind::Run),
        ),
        (
            "runs/2026-12/run-20261229T000000Z-a1b2c3/checkpoint.md",
            Some(Kind::Checkpoint),
        ),
        (
            "runs/2026-12/run-20261229T000000Z-a1b2c3/checkpoints/20261229T000000Z-a1b2c3.md",
            Some(Kind::Checkpoint),
        ),
        (
            "runs/2026-12/run-20261229T000000Z-a1b2c3/receipts/1.json",
            None,
        ),
        ("ledger/STATUS.md", Some(Kind::Project)),
        ("ledger/log/2026-01-02.md", Some(Kind::ProjectLog)),
        ("ledger/evidence/fsync.md", Some(Kind::Evidence)),
        ("ledger/README.md", Some(Kind::Doc)),
        ("tools/STATUS.md", Some(Kind::Doc)),
        ("ledger/.draft.md", None),
        ("ledger/diagram.png", None),
    ];
    for (path, kind) in cases {
        assert_eq!(classify(path), kind, "{path}");
    }
}

/// A run directory not named `run-<stamp>-<hex>` is still a run: the
/// name is not parsed, and the ID is the manifest's `run_id`, else the
/// directory name. Unknown states and fields are kept.
#[test]
fn run_directories_of_any_name() -> Result<(), String> {
    let dir = "runs/2026-03-flush-replay";
    let manifest = format!("{dir}/manifest.json");
    assert_eq!(classify(&manifest), Some(Kind::Run));
    assert_eq!(
        classify(&format!("{dir}/checkpoint.md")),
        Some(Kind::Checkpoint)
    );
    assert_eq!(classify(&format!("{dir}/observations/o1.json")), None);
    assert_eq!(classify(&format!("{dir}/receipts/r1.json")), None);
    let text = br#"{"task": "Replay", "state": "parked", "owner_team": "quay"}"#;
    let facts = crate::parse::parse(&manifest, Kind::Run, text)?;
    let record = facts.record.ok_or("no record")?;
    assert_eq!(record.id, "2026-03-flush-replay");
    assert_eq!(record.status.as_deref(), Some("parked"));
    assert!(
        record.extra.contains("\"owner_team\":\"quay\""),
        "{}",
        record.extra
    );
    let named = br#"{"run_id": "replay-7", "state": "open"}"#;
    let facts = crate::parse::parse(&manifest, Kind::Run, named)?;
    assert_eq!(facts.record.ok_or("no record")?.id, "replay-7");
    Ok(())
}

const CLAIM_SAMPLES: [(Kind, &str, &str); 15] = [
    (
        Kind::Asset,
        "inventory/assets/svc-a.json",
        r#"{"id":"svc-a","aliases":["alpha"]}"#,
    ),
    (
        Kind::Relationship,
        "inventory/relationships/depends-on__a__b.json",
        r#"{"type":"depends-on","from":"a","to":"b","aliases":["ignored"]}"#,
    ),
    (
        Kind::Dossier,
        "inventory/dossiers/svc-a.md",
        "---\naliases: [alpha]\n---\n# D\n",
    ),
    (
        Kind::Proposal,
        "proposals/decision/2026-01-02-x/proposal.md",
        "---\nid: decision/2026-01-02-x\naliases: [alpha]\n---\n# P\n",
    ),
    (
        Kind::Ticket,
        "ktlo/2026/abc-1-x.md",
        "---\nticket: ABC-1\naliases: [alpha]\n---\n# T\n",
    ),
    (
        Kind::Investigation,
        "investigations/2026/2026-01-02-x/README.md",
        "---\nid: 2026/2026-01-02-x\naliases: [alpha]\n---\n# I\n",
    ),
    (
        Kind::Signature,
        "signatures/slow.md",
        "---\naliases: [alpha]\n---\n# S\n",
    ),
    (
        Kind::Runbook,
        "runbooks/ops/restart.md",
        "---\naliases: [alpha]\n---\n# R\n",
    ),
    (
        Kind::Run,
        "runs/run-1/manifest.json",
        r#"{"run_id":"run-1","state":"open","aliases":["ignored"]}"#,
    ),
    (Kind::Checkpoint, "runs/run-1/checkpoint.md", "# C\n"),
    (
        Kind::Correction,
        "corrections/c1.md",
        "---\naliases: [alpha]\n---\n# C\n",
    ),
    (
        Kind::Project,
        "ledger/STATUS.md",
        "---\nphase: active\naliases: [alpha]\n---\n# L\n",
    ),
    (Kind::ProjectLog, "ledger/log/2026-01-02.md", "# Log\n"),
    (
        Kind::Evidence,
        "ledger/evidence/e1.md",
        "---\naliases: [alpha]\n---\n# E\n",
    ),
    (Kind::Doc, "ledger/README.md", "# Doc\n"),
];

#[test]
fn closed_claims_table_matches_parser() -> Result<(), String> {
    for (kind, path, body) in CLAIM_SAMPLES {
        assert_eq!(classify(path), Some(kind), "{path}");
        let facts = crate::parse::parse(path, kind, body.as_bytes())?;
        let claims = kind.claims();
        match &facts.record {
            None => assert_eq!(claims.id, IdClaim::None, "{kind:?}"),
            Some(rec) => {
                assert!(kind.may_claim_id(path, &rec.id), "{kind:?} {}", rec.id);
                if claims.id == IdClaim::Path {
                    assert_eq!(kind.path_id(path).as_deref(), Some(rec.id.as_str()));
                }
            }
        }
        if !claims.alias {
            assert!(facts.aliases.is_empty(), "{kind:?} emitted aliases");
        }
    }
    Ok(())
}

#[test]
fn id_owner_and_claims_before_cover_two_and_three_claimants() {
    let p = [
        "inventory/assets/a.json",
        "inventory/assets/b.json",
        "inventory/assets/c.json",
    ];
    for (i, j) in [(0, 1), (1, 0), (0, 2), (2, 0), (1, 2), (2, 1)] {
        let (full, partial) = (id_owner([p[i], p[j]]), id_owner([p[j]]));
        assert_eq!(claims_before(p[i], partial), full != partial);
    }
    let perms = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for [u, r1, r2] in perms {
        let (full, partial) = (id_owner([p[u], p[r1], p[r2]]), id_owner([p[r1], p[r2]]));
        assert_eq!(claims_before(p[u], partial), full != partial);
    }
    assert!(claims_before(p[0], None));
}
