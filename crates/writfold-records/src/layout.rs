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
            Self::Asset
            | Self::Proposal
            | Self::Ticket
            | Self::Investigation
            | Self::Run
            | Self::Checkpoint
            | Self::ProjectLog
            | Self::Doc => None,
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

/// Whether `seg` is a month directory name `YYYY-MM` (#1825).
pub fn is_month(seg: &str) -> bool {
    let [y0, y1, y2, y3, b'-', m0, m1] = *seg.as_bytes() else {
        return false;
    };
    [y0, y1, y2, y3].iter().all(u8::is_ascii_digit)
        && ((m0 == b'0' && (b'1'..=b'9').contains(&m1))
            || (m0 == b'1' && (b'0'..=b'2').contains(&m1)))
}

/// The `YYYY-MM` month folder for a run ID `run-YYYYMMDD...` (#1825).
pub fn run_month(id: &str) -> Option<String> {
    let rest = id.strip_prefix("run-")?;
    let [y0, y1, y2, y3, m0, m1, d0, d1, ..] = *rest.as_bytes() else {
        return None;
    };
    if ![y0, y1, y2, y3, m0, m1, d0, d1]
        .iter()
        .all(u8::is_ascii_digit)
    {
        return None;
    }
    let year = rest.get(0..4)?;
    let mon = rest.get(4..6)?;
    let month = format!("{year}-{mon}");
    let day_ok = matches!(
        (d0, d1),
        (b'0', b'1'..=b'9') | (b'1'..=b'2', b'0'..=b'9') | (b'3', b'0'..=b'1')
    );
    (is_month(&month) && day_ok).then_some(month)
}

/// The KB-relative directory for a newly created run `id` (#1825):
/// `runs/<YYYY-MM>/<id>`. `None` when `id` carries no readable date.
pub fn new_run_dir(id: &str) -> Option<String> {
    run_month(id).map(|month| format!("runs/{month}/{id}"))
}

/// One KB-relative path under `runs/` split into its run directory, its run
/// directory name, and the path inside that run (#1825).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RunPath<'a> {
    /// `runs/<YYYY-MM>/<id>` or `runs/<id>`.
    pub dir: &'a str,
    /// `<id>`.
    pub id: &'a str,
    /// Everything after `<dir>/`.
    pub rest: &'a str,
}

/// Split a KB-relative path under `runs/` into `(dir, id, rest)`, accepting
/// both `runs/<YYYY-MM>/<id>/<rest>` (#1825) and legacy `runs/<id>/<rest>`.
pub fn split_run_path(path: &str) -> Option<RunPath<'_>> {
    let tail = path.strip_prefix("runs/")?;
    let (first, after_first) = tail.split_once('/')?;
    if first.is_empty() || after_first.is_empty() {
        return None;
    }
    if is_month(first)
        && let Some((id, rest)) = after_first.split_once('/')
        && !id.is_empty()
        && !rest.is_empty()
    {
        let dir_len = 5usize
            .checked_add(first.len())?
            .checked_add(1)?
            .checked_add(id.len())?;
        return Some(RunPath {
            dir: path.get(..dir_len)?,
            id,
            rest,
        });
    }
    let dir_len = 5usize.checked_add(first.len())?;
    Some(RunPath {
        dir: path.get(..dir_len)?,
        id: first,
        rest: after_first,
    })
}

/// Whether `rest` (the path inside a run directory) is a checkpoint file:
/// legacy `checkpoint.md` or a create-only entry `checkpoints/<name>.md` (#1774).
pub fn is_checkpoint_rest(rest: &str) -> bool {
    rest == "checkpoint.md"
        || rest.strip_prefix("checkpoints/").is_some_and(|name| {
            !name.is_empty()
                && !name.contains('/')
                && !name.starts_with('.')
                && name.ends_with(".md")
        })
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
    if let Some(rp) = split_run_path(path) {
        return match rp.rest {
            "manifest.json" => Some(Kind::Run),
            rest if is_checkpoint_rest(rest) => Some(Kind::Checkpoint),
            rest if matches!(
                rest.split('/').next(),
                Some("observations" | "receipts" | "evidence")
            ) =>
            {
                None
            }
            _ => Some(Kind::Doc),
        };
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
mod tests;
