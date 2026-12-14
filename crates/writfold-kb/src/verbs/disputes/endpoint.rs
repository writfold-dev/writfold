//! Exact decision identity and applicability at the answer's snapshot.
use crate::index::query;
use crate::revision::chain;
use crate::session::Session;
use crate::verbs::decision_source::{self, Gap};
use crate::workspace::{CANCELLED, budgets};
use writfold_core::{conflict, decision::State, guard::Fact, revision::Successor};
use writfold_runtime::git::{GitExecutable, kb_blob_id};
use writfold_sources::frontmatter::{FrontmatterBlock, parse_frontmatter};

const QUALIFIERS: [&str; 5] = [
    "project",
    "target",
    "target_revision",
    "scope",
    "environment",
];

pub(super) struct Endpoint {
    pub state: State,
    pub blob: Option<String>,
    pub reason: Option<&'static str>,
    pub limited: bool,
    subject: Option<String>,
    qualifiers: Option<[Option<String>; 5]>,
}

fn scalar(fields: &FrontmatterBlock, name: &str) -> Option<Option<String>> {
    let value = fields.get_or(name, "").trim();
    if value == "null" || value.chars().any(char::is_control) {
        return None;
    }
    Some((!value.is_empty()).then(|| value.to_owned()))
}

fn qualifiers(fields: &FrontmatterBlock) -> Option<[Option<String>; 5]> {
    let mut values: [Option<String>; 5] = Default::default();
    for (slot, name) in values.iter_mut().zip(QUALIFIERS) {
        *slot = scalar(fields, name)?;
    }
    Some(values)
}

fn compare(left: &Endpoint, right: &Endpoint) -> Option<bool> {
    let mut equal = true;
    for (a, b) in left
        .qualifiers
        .as_ref()?
        .iter()
        .zip(right.qualifiers.as_ref()?)
    {
        if a.is_some() != b.is_some() {
            return None;
        }
        equal &= a == b;
    }
    Some(equal)
}

pub(super) fn scope(left: &Endpoint, right: &Endpoint, unconditional: bool) -> Fact {
    let subjects = left.subject.as_ref().zip(right.subject.as_ref());
    conflict::scope(
        subjects.map(|(a, b)| a == b),
        compare(left, right),
        unconditional,
    )
}

fn blob(session: &Session<'_>, git: Option<&GitExecutable<'_>>, raw: &str) -> Option<String> {
    // `--at` has no work tree. Only the object format comes from the repository.
    let repo = session
        .ws
        .repo
        .as_ref()
        .or_else(|| session.origin.as_ref().map(|(repo, _)| repo))?;
    let id = kb_blob_id(
        git?,
        &repo.git_dir,
        raw.as_bytes(),
        budgets().ok()?,
        &CANCELLED,
    )
    .ok()?;
    Some(id.as_str().to_owned())
}

impl Endpoint {
    pub fn unknown(reason: &'static str) -> Self {
        Self {
            state: State::Other,
            blob: None,
            reason: Some(reason),
            limited: false,
            subject: None,
            qualifiers: None,
        }
    }

    pub fn read(session: &Session<'_>, git: Option<&GitExecutable<'_>>, id: &str) -> Self {
        if !id
            .strip_prefix("proposal/decision/")
            .is_some_and(|name| !name.trim().is_empty())
        {
            return Self::unknown("not a canonical decision ID");
        }
        let Ok(Some(rec)) = query::record(&session.conn, id) else {
            return Self::unknown("decision not found");
        };
        if rec.kind != "decision" {
            return Self::unknown("not a decision");
        }
        let raw = match decision_source::read(session, &rec) {
            Ok(raw) => raw,
            Err(Gap::Limit) => {
                return Self {
                    limited: true,
                    ..Self::unknown("decision exceeds 4 MiB")
                };
            }
            Err(Gap::Unreadable) => {
                return Self::unknown("duplicate, changed or unreadable decision");
            }
        };
        let Ok(fields) = parse_frontmatter(&raw) else {
            return Self::unknown("invalid decision front matter");
        };
        if fields.get("id") != id.strip_prefix("proposal/")
            || fields.get("kind").is_some_and(|kind| kind != "decision")
            || fields.get("status") != rec.status.as_deref()
        {
            return Self::unknown("inconsistent decision claim");
        }
        let Some(blob) = blob(session, git, &raw) else {
            return Self::unknown("decision blob unavailable");
        };
        let state = State::parse(fields.get_or("status", ""));
        // A told chain confirms replacement but never substitutes the successor.
        let (state, reason) = if matches!(state, State::Superseded | State::Rejected)
            && !chain::walk(session, rec).is_ok_and(|chain| chain.told != Successor::Unknown)
        {
            (State::Other, Some("successor unknown"))
        } else {
            (
                state,
                (state == State::Other).then_some("decision status unknown"),
            )
        };
        Self {
            state,
            reason,
            blob: Some(blob),
            limited: false,
            subject: scalar(&fields, "target_source").flatten(),
            qualifiers: qualifiers(&fields),
        }
    }
}
