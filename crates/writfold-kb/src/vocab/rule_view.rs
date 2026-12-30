//! Consistent snapshot builder for `.vocab` rule evaluation (#1759).
use super::Vocabulary;
use super::live::Closes;
use super::places_rel::Table;
use super::rule_compile::CompiledRule;
use crate::index::IndexState;
use crate::index::query::{self, Rec};
use crate::session::Session;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use writfold_core::guard::Fact;
use writfold_core::rule::view::{ViewSlot, un_t};

/// Snapshot of all KB records + edges for judging all rules in one pass.
pub struct RuleSnapshot {
    pub records: Vec<Rec>,
    pub parsed_extra: Vec<Option<Value>>,
    pub id_to_idx: BTreeMap<String, usize>,
    pub aliases: BTreeMap<String, Vec<usize>>,
    pub edges: Vec<(usize, String, usize, bool)>,
    pub unread_files: Vec<String>,
    pub settled: bool,
    pub moving: bool,
}

impl RuleSnapshot {
    /// Load one consistent snapshot of all records and links from SQLite (retrying
    /// up to 3× if the index moves while reading; `moving = true` if still moving).
    pub fn load(session: &Session<'_>, vocab: &Vocabulary) -> crate::error::Result<Self> {
        let mut last_snap = None;
        for _ in 0..3 {
            let before = generation_of(session);
            let snap = Self::read_once(session, vocab)?;
            let after = generation_of(session);
            if before == after {
                return Ok(snap);
            }
            last_snap = Some(snap);
        }
        let mut snap = last_snap.unwrap_or_else(Self::empty_moving);
        snap.moving = true;
        snap.settled = false;
        Ok(snap)
    }

    fn empty_moving() -> Self {
        Self {
            records: Vec::new(),
            parsed_extra: Vec::new(),
            id_to_idx: BTreeMap::new(),
            aliases: BTreeMap::new(),
            edges: Vec::new(),
            unread_files: Vec::new(),
            settled: false,
            moving: true,
        }
    }

    fn read_once(session: &Session<'_>, vocab: &Vocabulary) -> crate::error::Result<Self> {
        let records = query::records(
            &session.conn,
            "kind IN ('asset','decision','ticket','investigation','signature','correction','runbook') ORDER BY id",
            &[],
        )?;
        let (id_to_idx, parsed_extra, aliases) = index_records(&records);
        let mut unread_files = Vec::new();
        let mut st = session.conn.prepare_cached(
            "SELECT path FROM files WHERE parse_status <> 'ok' OR path IN (SELECT path FROM dups) ORDER BY path",
        )?;
        for row in st.query_map([], |r| r.get::<_, String>(0))? {
            unread_files.push(row?);
        }
        unread_files.extend(vocab.unread_files(true, true, true));
        let behind = matches!(session.index, IndexState::Behind(_));
        let settled = !behind && unread_files.is_empty();
        let edges = collect_edges(
            session,
            vocab,
            &records,
            &parsed_extra,
            &id_to_idx,
            &aliases,
        )?;
        Ok(Self {
            records,
            parsed_extra,
            id_to_idx,
            aliases,
            edges,
            unread_files,
            settled,
            moving: false,
        })
    }

    pub fn dom_sizes(&self, compiled: &CompiledRule, vocab: &Vocabulary) -> Vec<usize> {
        compiled
            .dom_kinds
            .iter()
            .map(|opt| match opt {
                None => self.records.len(),
                Some(k) => self
                    .records
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| self.in_kind(vocab, *i, k) != Fact::Unmet)
                    .count(),
            })
            .collect()
    }

    pub(super) fn in_kind(&self, vocab: &Vocabulary, idx: usize, want: &str) -> Fact {
        let Some(rec) = self.records.get(idx) else {
            return Fact::Unmet;
        };
        if rec.kind != "asset" {
            let matches = rec.kind == want || (rec.kind == "proposal" && want == "decision");
            return un_t(ViewSlot::Read, true, false, matches, self.settled);
        }
        let own = self
            .parsed_extra
            .get(idx)
            .and_then(Option::as_ref)
            .and_then(|v| v.get("kind"))
            .and_then(Value::as_str);
        let Some(kname) = own else {
            return un_t(ViewSlot::Read, true, false, false, self.settled);
        };
        if kname == want {
            return un_t(ViewSlot::Read, true, false, true, self.settled);
        }
        let listed: Vec<bool> = vocab
            .kinds
            .files
            .iter()
            .map(|f| f.qname() == want || f.stem == want)
            .collect();
        let atom = match vocab.kinds.find("", kname) {
            super::names::Found::One(at) => vocab.is_a_graph(&listed, at),
            _ => Fact::Unmet,
        };
        match atom {
            Fact::Met => un_t(ViewSlot::Read, true, false, true, self.settled),
            Fact::Unmet => un_t(ViewSlot::Read, true, false, false, self.settled),
            Fact::Unknown => Fact::Unknown,
        }
    }
}

type IndexedRecords = (
    BTreeMap<String, usize>,
    Vec<Option<Value>>,
    BTreeMap<String, Vec<usize>>,
);

fn index_records(records: &[Rec]) -> IndexedRecords {
    let mut id_to_idx = BTreeMap::new();
    let mut parsed_extra = Vec::with_capacity(records.len());
    let mut aliases: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, rec) in records.iter().enumerate() {
        id_to_idx.insert(rec.id.clone(), i);
        let val = serde_json::from_str::<Value>(&rec.extra).ok();
        if let Some(Value::Object(map)) = &val {
            if let Some(Value::Array(list)) = map.get("aliases") {
                for item in list {
                    if let Some(s) = item.as_str() {
                        aliases.entry(s.to_owned()).or_default().push(i);
                    }
                }
            }
            if let Some(Value::String(loc)) = map.get("locator") {
                aliases.entry(loc.clone()).or_default().push(i);
            }
        }
        parsed_extra.push(val);
    }
    (id_to_idx, parsed_extra, aliases)
}

fn generation_of(session: &Session<'_>) -> Option<u64> {
    let path = session
        .ws
        .repo
        .as_ref()
        .map(|r| r.git_dir.join("writfold/kb-generation"))?;
    crate::files::text(&path).ok()?.trim().parse::<u64>().ok()
}

fn collect_edges(
    session: &Session<'_>,
    vocab: &Vocabulary,
    records: &[Rec],
    parsed_extra: &[Option<Value>],
    id_to_idx: &BTreeMap<String, usize>,
    aliases: &BTreeMap<String, Vec<usize>>,
) -> crate::error::Result<Vec<(usize, String, usize, bool)>> {
    let mut out = Vec::new();
    collect_rel_edges(session, vocab, records, id_to_idx, &mut out);
    collect_via_edges(vocab, parsed_extra, id_to_idx, aliases, &mut out);
    let mut st = session
        .conn
        .prepare_cached("SELECT src, rel, dst FROM edges WHERE origin = 'authored'")?;
    for row in st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })? {
        let (src, kind, dst) = row?;
        if let (Some(&i), Some(&j)) = (id_to_idx.get(&src), id_to_idx.get(&dst)) {
            out.push((i, kind, j, false));
        }
    }
    Ok(out)
}

fn collect_rel_edges(
    session: &Session<'_>,
    vocab: &Vocabulary,
    records: &[Rec],
    id_to_idx: &BTreeMap<String, usize>,
    out: &mut Vec<(usize, String, usize, bool)>,
) {
    let snap = session.snapshot();
    let mut rel_names: BTreeSet<String> =
        super::LINK_TYPES.iter().map(|s| (*s).to_owned()).collect();
    for f in &vocab.relations.files {
        if f.value.is_ok() {
            rel_names.insert(f.qname());
        }
    }
    for rel in &rel_names {
        let closes = match vocab.relations.get(rel) {
            Some(r) => Closes::of(&Table::of(vocab, "", r.lifecycle.as_deref())),
            None => Closes::of(&Table::Builtin),
        };
        for (i, rec) in records.iter().enumerate() {
            if rec.kind != "asset" {
                continue;
            }
            let facts = snap.facts(&rec.id, rel, None, &closes);
            for (dst_id, _) in &facts.ends {
                if let Some(&j) = id_to_idx.get(dst_id) {
                    out.push((i, rel.clone(), j, false));
                }
            }
        }
    }
}

fn collect_via_edges(
    vocab: &Vocabulary,
    parsed_extra: &[Option<Value>],
    id_to_idx: &BTreeMap<String, usize>,
    aliases: &BTreeMap<String, Vec<usize>>,
    out: &mut Vec<(usize, String, usize, bool)>,
) {
    let mut via_fields = Vec::new();
    for f in &vocab.kinds.files {
        if let Ok(k) = &f.value {
            for fd in &k.fields {
                if let Some(via) = &fd.via {
                    let pair = (fd.key.value.clone(), via.value.clone());
                    if !via_fields.contains(&pair) {
                        via_fields.push(pair);
                    }
                }
            }
        }
    }
    for (i, extra) in parsed_extra.iter().enumerate() {
        let Some(Value::Object(map)) = extra else {
            continue;
        };
        for (field, rel) in &via_fields {
            let Some(Value::String(target)) = map.get(field) else {
                continue;
            };
            if let Some(&j) = id_to_idx.get(target) {
                out.push((i, rel.clone(), j, false));
            } else if let Some(hits) = aliases.get(target)
                && hits.len() == 1
                && let Some(&j) = hits.first()
            {
                out.push((i, rel.clone(), j, true));
            }
        }
    }
}
