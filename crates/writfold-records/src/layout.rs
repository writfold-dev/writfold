//! Path to record kind. A KB root holds `inventory/assets/`; everything else
//! is classified by its position under the root. Dot-prefixed names (temporary
//! files, local tool state) are never inputs.

/// The kind of one input file.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Kind {
    Asset,
    Relationship,
    Dossier,
    Proposal,
    Ticket,
    Investigation,
    Signature,
    Runbook,
    Run,
    Checkpoint,
    Correction,
    Project,
    ProjectLog,
    Evidence,
    Doc,
}

const KINDS: [(Kind, &str); 15] = [
    (Kind::Asset, "asset"),
    (Kind::Relationship, "relationship"),
    (Kind::Dossier, "dossier"),
    (Kind::Proposal, "decision"),
    (Kind::Ticket, "ticket"),
    (Kind::Investigation, "investigation"),
    (Kind::Signature, "signature"),
    (Kind::Runbook, "runbook"),
    (Kind::Run, "run"),
    (Kind::Checkpoint, "checkpoint"),
    (Kind::Correction, "correction"),
    (Kind::Project, "project"),
    (Kind::ProjectLog, "log"),
    (Kind::Evidence, "evidence"),
    (Kind::Doc, "doc"),
];

/// Which IDs an unread file of a record kind may claim (#1789).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdClaim {
    /// Files of this kind never claim a record ID.
    None,
    /// The file path fixes the exact ID (`Kind::path_id`).
    Path,
    /// The file content chooses the ID under this fixed prefix.
    Prefix(&'static str),
    /// The file content may claim any ID.
    Any,
}

/// What an unread file of a record family can claim (#1789): one closed
/// table shared by the index and `vocab::link_end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claims {
    pub id: IdClaim,
    pub alias: bool,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        KINDS
            .iter()
            .find(|(kind, _)| *kind == self)
            .map_or("doc", |(_, name)| name)
    }

    pub fn parse(name: &str) -> Option<Self> {
        KINDS
            .iter()
            .find(|(_, text)| *text == name)
            .map(|(kind, _)| *kind)
    }

    /// Kinds whose file must yield a record identity; failing that, the file
    /// is unreadable rather than a plain document.
    pub fn needs_identity(self) -> bool {
        !matches!(self, Self::Checkpoint | Self::ProjectLog | Self::Doc)
    }

    /// What an unread file of this kind could claim (#1789): one closed
    /// table over every record family.
    pub fn claims(self) -> Claims {
        match self {
            Self::Asset | Self::Ticket => Claims {
                id: IdClaim::Any,
                alias: true,
            },
            Self::Relationship => Claims {
                id: IdClaim::Path,
                alias: false,
            },
            Self::Dossier
            | Self::Signature
            | Self::Runbook
            | Self::Correction
            | Self::Project
            | Self::Evidence => Claims {
                id: IdClaim::Path,
                alias: true,
            },
            Self::Proposal => Claims {
                id: IdClaim::Prefix("proposal/"),
                alias: true,
            },
            Self::Investigation => Claims {
                id: IdClaim::Prefix("inv:"),
                alias: true,
            },
            Self::Run => Claims {
                id: IdClaim::Any,
                alias: false,
            },
            Self::Checkpoint | Self::ProjectLog | Self::Doc => Claims {
                id: IdClaim::None,
                alias: false,
            },
        }
    }

    /// The exact ID determined by `path` for kinds with `IdClaim::Path`.
    pub fn path_id(self, path: &str) -> Option<String> {
        let mut parts = path.split('/');
        let first = parts.next().unwrap_or_default();
        let second = parts.next().unwrap_or_default();
        let name = stem(path);
        match self {
            Self::Relationship => Some(format!("rel:{name}")),
            Self::Signature => Some(format!("sig:{name}")),
            Self::Runbook => Some(format!("runbook:{second}/{name}")),
            Self::Dossier => Some(format!("dossier:{name}")),
            Self::Correction => Some(format!("correction:{name}")),
            Self::Project => Some(format!("project:{first}")),
            Self::Evidence => Some(format!("ev:{first}/{name}")),
            _ => None,
        }
    }

    /// Whether an unread file at `path` of this kind could claim `id`.
    pub fn may_claim_id(self, path: &str, id: &str) -> bool {
        match self.claims().id {
            IdClaim::None => false,
            IdClaim::Path => self.path_id(path).as_deref() == Some(id),
            IdClaim::Prefix(prefix) => id.starts_with(prefix),
            IdClaim::Any => true,
        }
    }
}

/// Who holds a claimed ID when multiple files claim it (#1789): the
/// earliest path in byte order wins, matching `PHASE_B_RECORDS`'s
/// `min(path)`.
pub fn id_owner<'a>(paths: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    paths.into_iter().min()
}

/// Whether an unread file at `unread_path` would win an ID before the
/// read file at `holder` (or claim an unheld ID when `holder` is `None`).
pub fn claims_before(unread_path: &str, holder: Option<&str>) -> bool {
    match holder {
        None => true,
        Some(path) => id_owner([unread_path, path]) == Some(unread_path),
    }
}

/// Top-level names that are never projects.
pub const RESERVED: [&str; 9] = [
    "inventory",
    "runs",
    "proposals",
    "tools",
    "ktlo",
    "investigations",
    "signatures",
    "runbooks",
    "queries",
];

/// The project a top-level directory names, if it is one. `corrections/`
/// holds correction records, so it is not a project either.
pub fn project_name(top: &str) -> Option<&str> {
    (!top.starts_with('.') && !RESERVED.contains(&top) && top != "corrections").then_some(top)
}

/// The kind of a root-relative `/`-separated path, or `None` when the path
/// is not an input (another extension, a dot name, or an ignored area).
pub fn classify(path: &str) -> Option<Kind> {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.iter().any(|p| p.is_empty() || p.starts_with('.')) {
        return None;
    }
    let name = parts.last()?;
    let markdown = name.ends_with(".md");
    if !markdown && !name.ends_with(".json") {
        return None;
    }
    match parts.as_slice() {
        ["inventory", "assets", _] => (!markdown).then_some(Kind::Asset),
        ["inventory", "relationships", _] => (!markdown).then_some(Kind::Relationship),
        ["inventory", "dossiers", _] if markdown => Some(Kind::Dossier),
        ["inventory", "cursors", ..] => None,
        ["proposals", _, _, "proposal.md"] => Some(Kind::Proposal),
        ["proposals", _, file]
            if markdown && file.chars().next().is_some_and(|c| c.is_ascii_digit()) =>
        {
            Some(Kind::Proposal)
        }
        ["ktlo", _, _] if markdown => Some(Kind::Ticket),
        ["investigations", _, _, "README.md"] => Some(Kind::Investigation),
        ["signatures", _] if markdown => Some(Kind::Signature),
        ["runbooks", _, _] if markdown => Some(Kind::Runbook),
        ["runs", _, "manifest.json"] => Some(Kind::Run),
        ["runs", _, "checkpoint.md"] => Some(Kind::Checkpoint),
        ["runs", _, "observations" | "receipts" | "evidence", ..] => None,
        ["corrections", _] if markdown => Some(Kind::Correction),
        [top, "STATUS.md"] if project_name(top).is_some() => Some(Kind::Project),
        [top, "log", _] if markdown && project_name(top).is_some() => Some(Kind::ProjectLog),
        [top, "evidence", _] if markdown && project_name(top).is_some() => Some(Kind::Evidence),
        _ => Some(Kind::Doc),
    }
}

/// The top-level directory of a nested path.
pub fn first_segment(path: &str) -> Option<&str> {
    path.split_once('/').map(|(top, _)| top)
}

/// The file name without its extension.
pub fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The run's state file, beside its record.
pub const SIDECAR: &str = "writfold-run.json";

#[cfg(test)]
mod tests {
    use super::{Kind, classify};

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
            ("runs/run-x/receipts/1.json", None),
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
            "inventory/assets/a.json",
            r#"{"id":"svc-a","aliases":["alpha"]}"#,
        ),
        (
            Kind::Relationship,
            "inventory/relationships/r.json",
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
            "---\nid: p1\naliases: [alpha]\n---\n# P\n",
        ),
        (
            Kind::Ticket,
            "ktlo/2026/abc-1-x.md",
            "---\nticket: ABC-1\naliases: [alpha]\n---\n# T\n",
        ),
        (
            Kind::Investigation,
            "investigations/2026/2026-01-02-x/README.md",
            "---\nid: i1\naliases: [alpha]\n---\n# I\n",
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
                None => assert_eq!(claims.id, super::IdClaim::None, "{kind:?}"),
                Some(rec) => {
                    assert!(kind.may_claim_id(path, &rec.id), "{kind:?} {}", rec.id);
                    if claims.id == super::IdClaim::Path {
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
            let (full, partial) = (super::id_owner([p[i], p[j]]), super::id_owner([p[j]]));
            assert_eq!(super::claims_before(p[i], partial), full != partial);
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
            let (full, partial) = (
                super::id_owner([p[u], p[r1], p[r2]]),
                super::id_owner([p[r1], p[r2]]),
            );
            assert_eq!(super::claims_before(p[u], partial), full != partial);
        }
        assert!(super::claims_before(p[0], None));
    }
}
