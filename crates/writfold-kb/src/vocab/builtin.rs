//! The six built-in record kinds as vocabulary declarations (#1763):
//! `decision`, `ticket`, `investigation`, `signature`, `correction` and
//! `runbook`. Listed as `[built-in]` by `kb vocab` and `kb vocab --json`,
//! and used by [`super::sema_graph`] to verify that any project extension
//! only narrows them (`writfold_core::vocab::graph::extension_valid`).
use super::{FieldType, Format};
use crate::write::record::{ORIGIN_FIELD, ORIGINS, TICKET_STATES};

/// One field of a built-in record kind.
#[derive(Clone, Copy, Debug)]
pub struct BuiltinField {
    pub key: &'static str,
    pub ty: FieldType,
    pub required: bool,
    pub format: Option<Format>,
    pub allowed: &'static [&'static str],
}

/// One built-in record kind declaration.
#[derive(Clone, Copy, Debug)]
pub struct BuiltinKind {
    pub name: &'static str,
    pub description: &'static str,
    pub lifecycle: Option<&'static str>,
    pub states: &'static [&'static str],
    pub fields: &'static [BuiltinField],
    pub relations: &'static [&'static str],
}

const DECISION_STATES: [&str; 10] = [
    "draft",
    "proposed",
    "accepted",
    "deferred",
    "rejected",
    "landing",
    "applied",
    "verified",
    "regressed",
    "superseded",
];

const INVESTIGATION_STATES: [&str; 4] = ["open", "monitoring", "concluded", "abandoned"];

const DECISION_FIELDS: [BuiltinField; 7] = [
    BuiltinField {
        key: "id",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "title",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "status",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &DECISION_STATES,
    },
    BuiltinField {
        key: "created",
        ty: FieldType::String,
        required: false,
        format: Some(Format::Date),
        allowed: &[],
    },
    BuiltinField {
        key: "updated",
        ty: FieldType::String,
        required: false,
        format: Some(Format::Date),
        allowed: &[],
    },
    BuiltinField {
        key: ORIGIN_FIELD,
        ty: FieldType::String,
        required: false,
        format: None,
        allowed: &ORIGINS,
    },
    BuiltinField {
        key: "summary",
        ty: FieldType::String,
        required: false,
        format: None,
        allowed: &[],
    },
];

const TICKET_FIELDS: [BuiltinField; 7] = [
    BuiltinField {
        key: "id",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "title",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "status",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &TICKET_STATES,
    },
    BuiltinField {
        key: "project",
        ty: FieldType::String,
        required: false,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "created",
        ty: FieldType::String,
        required: false,
        format: Some(Format::Date),
        allowed: &[],
    },
    BuiltinField {
        key: "updated",
        ty: FieldType::String,
        required: false,
        format: Some(Format::Date),
        allowed: &[],
    },
    BuiltinField {
        key: "summary",
        ty: FieldType::String,
        required: false,
        format: None,
        allowed: &[],
    },
];

const INVESTIGATION_FIELDS: [BuiltinField; 6] = [
    BuiltinField {
        key: "id",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "title",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "status",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &INVESTIGATION_STATES,
    },
    BuiltinField {
        key: "created",
        ty: FieldType::String,
        required: false,
        format: Some(Format::Date),
        allowed: &[],
    },
    BuiltinField {
        key: "updated",
        ty: FieldType::String,
        required: false,
        format: Some(Format::Date),
        allowed: &[],
    },
    BuiltinField {
        key: "summary",
        ty: FieldType::String,
        required: false,
        format: None,
        allowed: &[],
    },
];

const BASIC_FIELDS: [BuiltinField; 4] = [
    BuiltinField {
        key: "id",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "title",
        ty: FieldType::String,
        required: true,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "status",
        ty: FieldType::String,
        required: false,
        format: None,
        allowed: &[],
    },
    BuiltinField {
        key: "summary",
        ty: FieldType::String,
        required: false,
        format: None,
        allowed: &[],
    },
];

/// The six built-in record kinds, sorted by name.
pub const BUILTIN_KINDS: [BuiltinKind; 6] = [
    BuiltinKind {
        name: "correction",
        description: "A recorded correction to earlier knowledge",
        lifecycle: None,
        states: &[],
        fields: &BASIC_FIELDS,
        relations: &["concerns", "documents"],
    },
    BuiltinKind {
        name: "decision",
        description: "An architectural or project decision",
        lifecycle: Some("decision"),
        states: &DECISION_STATES,
        fields: &DECISION_FIELDS,
        relations: &["supersedes", "concerns", "implements", "documents"],
    },
    BuiltinKind {
        name: "investigation",
        description: "An inquiry with hypotheses and evidence",
        lifecycle: Some("investigation"),
        states: &INVESTIGATION_STATES,
        fields: &INVESTIGATION_FIELDS,
        relations: &["concerns", "documents"],
    },
    BuiltinKind {
        name: "runbook",
        description: "An operational procedure",
        lifecycle: None,
        states: &[],
        fields: &BASIC_FIELDS,
        relations: &["concerns", "documents"],
    },
    BuiltinKind {
        name: "signature",
        description: "A known failure or signal pattern",
        lifecycle: None,
        states: &[],
        fields: &BASIC_FIELDS,
        relations: &["alerts-on", "concerns", "documents"],
    },
    BuiltinKind {
        name: "ticket",
        description: "A tracked work item",
        lifecycle: Some("ticket"),
        states: &TICKET_STATES,
        fields: &TICKET_FIELDS,
        relations: &["concerns", "implements", "documents"],
    },
];

/// Find a built-in record kind by its root name.
pub fn find(name: &str) -> Option<&'static BuiltinKind> {
    BUILTIN_KINDS.iter().find(|k| k.name == name)
}
