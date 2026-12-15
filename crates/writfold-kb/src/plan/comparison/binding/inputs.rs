//! Exact keys are shared by both bindings. Only original strings, never the
//! temporary numbers or display paths, enter the observation's dimensions.
use super::Read;
use crate::gate::receipt::canonical;
use crate::plan::premise::{Recorded, is_id};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use writfold_core::exit_inputs::{Inputs, exit_inputs};
use writfold_domain::GitObjectId;

// Bound both inventories before the kernel's quadratic join. Never truncate.
const LIMIT: usize = 4096;

#[derive(Default)]
pub(super) struct Keys(BTreeMap<String, usize>);

impl Keys {
    fn intern(&mut self, text: &str) -> usize {
        if text.is_empty() {
            return 0;
        }
        let next = self.0.len() + 1;
        *self.0.entry(text.to_owned()).or_insert(next)
    }

    pub(super) fn key(&mut self, text: &str) -> u64 {
        self.intern(text) as u64
    }
}

pub(super) fn join(witness: &Value, rows: &[Recorded], keys: &mut Keys) -> Read<Option<Vec<u8>>> {
    // This format has no independent unordered declaration. Without the
    // array we cannot establish even the set, let alone an empty set.
    let ids = witness["premises"].as_array().ok_or("premises-missing")?;
    if ids.len() > LIMIT || rows.len() > LIMIT {
        return Err("premises-limit");
    }
    let mut declared = Vec::with_capacity(ids.len());
    for id in ids {
        let id = id.as_str().filter(|s| is_id(s)).ok_or("premises-invalid")?;
        declared.push(keys.intern(id));
    }
    let mut recorded = Vec::with_capacity(rows.len());
    let mut strings = BTreeMap::new();
    for row in rows {
        if !is_id(&row.record) || row.blob.parse::<GitObjectId>().is_err() {
            return Err("premises-invalid");
        }
        let record = keys.intern(&row.record);
        let blob = keys.intern(&row.blob);
        strings.insert(record, row.record.as_str());
        strings.insert(blob, row.blob.as_str());
        recorded.push((record, blob));
    }
    match exit_inputs(&declared, true, &recorded) {
        Inputs::Invalid => Ok(None),
        Inputs::Unknown => Ok(Some(Vec::new())),
        Inputs::Known(pairs) => {
            let mut ordered = Vec::with_capacity(pairs.len());
            for (record, blob) in pairs {
                let id = strings.get(&record).ok_or("premises-invalid")?;
                let revision = strings.get(&blob).ok_or("premises-invalid")?;
                ordered.push((id, revision));
            }
            Ok(Some(canonical(&json!(ordered)).into_bytes()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, blob: &str) -> Recorded {
        Recorded {
            record: id.into(),
            path: "display.md".into(),
            blob: blob.into(),
        }
    }

    #[test]
    fn only_an_explicit_declaration_can_establish_empty() {
        let mut keys = Keys::default();
        for witness in [
            json!({}),
            json!({"premises": null}),
            json!({"premises": ""}),
        ] {
            assert!(join(&witness, &[], &mut keys).is_err());
        }
        assert_eq!(
            join(&json!({"premises": []}), &[], &mut keys),
            Ok(Some(b"[]".to_vec()))
        );
    }

    #[test]
    fn bad_rows_are_never_discarded_or_filled_in() {
        let mut keys = Keys::default();
        let blob = "f".repeat(64);
        let a = row("A", &blob);
        let b = row("B", &blob);
        let witness = json!({"premises": ["A", "B"]});
        for rows in [
            vec![a.clone()],
            vec![a.clone(), a.clone()],
            vec![a.clone(), row("C", &blob)],
            vec![a.clone(), b.clone(), row("C", &blob)],
        ] {
            assert_eq!(join(&witness, &rows, &mut keys), Ok(None));
        }
        for bad in ["short", &"A".repeat(40), &"g".repeat(64)] {
            assert!(join(&witness, &[a.clone(), row("B", bad)], &mut keys).is_err());
        }
        let rows = [a, b];
        assert_eq!(
            join(&json!({"premises": ["B", "B"]}), &rows, &mut keys),
            Ok(None)
        );
        assert!(join(&witness, &rows, &mut keys).is_ok_and(|v| v.is_some()));
    }

    #[test]
    fn either_inventory_can_exceed_the_join_limit() {
        let mut keys = Keys::default();
        let witness = json!({"premises": vec!["A"; LIMIT + 1]});
        assert_eq!(join(&witness, &[], &mut keys), Err("premises-limit"));
        let rows = vec![row("A", &"a".repeat(40)); LIMIT + 1];
        assert_eq!(
            join(&json!({"premises": []}), &rows, &mut keys),
            Err("premises-limit")
        );
    }
}
