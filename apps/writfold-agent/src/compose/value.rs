//! Bounded Starlark value validation, deterministic JSON serialization,
//! insertion-ordered formatting, and pointer-address rejection (#1863).
use super::marker::as_marker;
use serde_json::{Map, Value as Json};
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::structs::{AllocStruct, StructRef};
use starlark::values::tuple::TupleRef;
use starlark::values::{Heap, Value};

/// Maximum nesting depth when validating/serializing a value.
const MAX_VALUE_DEPTH: usize = 32;

/// Recursively verify every integer inside `val` fits in signed 64-bit `i64`.
pub fn check_int_cap(val: Value<'_>, depth: usize) -> Result<(), String> {
    if depth > MAX_VALUE_DEPTH {
        return Err("value nesting exceeds maximum depth".into());
    }
    if val.get_type() == "int" {
        if val.unpack_i32().is_none() && val.to_str().parse::<i64>().is_err() {
            return Err("integer exceeds 64-bit cap".into());
        }
        return Ok(());
    }
    let next = depth.saturating_add(1);
    if let Some(list) = ListRef::from_value(val) {
        for item in list.iter() {
            check_int_cap(item, next)?;
        }
    } else if let Some(tuple) = TupleRef::from_value(val) {
        for item in tuple.iter() {
            check_int_cap(item, next)?;
        }
    } else if let Some(dict) = DictRef::from_value(val) {
        for (k, v) in dict.iter() {
            check_int_cap(k, next)?;
            check_int_cap(v, next)?;
        }
    }
    Ok(())
}

/// Validate a Starlark value against the integer cap and byte cap, producing
/// both deterministic JSON and insertion-ordered human display text (with zero
/// memory addresses).
pub fn serialize_value(val: Value<'_>, max_bytes: usize) -> Result<(Json, String), String> {
    let mut budget = max_bytes;
    let json = to_json_inner(val, 0, &mut budget)?;
    let mut text = String::new();
    let mut text_budget = max_bytes;
    format_ordered(val, 0, &mut text, &mut text_budget)?;
    if has_pointer_address(&text) {
        return Err("refused: printed value contains a memory address".into());
    }
    Ok((json, text))
}

fn spend(budget: &mut usize, cost: usize) -> Result<(), String> {
    if cost > *budget {
        return Err("value exceeds byte cap".into());
    }
    *budget = budget.saturating_sub(cost);
    Ok(())
}

fn to_json_inner(val: Value<'_>, depth: usize, budget: &mut usize) -> Result<Json, String> {
    if depth > MAX_VALUE_DEPTH {
        return Err("value nesting exceeds maximum depth".into());
    }
    if let Some(marker) = as_marker(val) {
        let label = format!("planned #{}", marker.id);
        spend(budget, label.len().saturating_add(2))?;
        return Ok(Json::String(label));
    }
    if val.is_none() {
        spend(budget, 4)?;
        return Ok(Json::Null);
    }
    if let Some(b) = val.unpack_bool() {
        spend(budget, if b { 4 } else { 5 })?;
        return Ok(Json::Bool(b));
    }
    if val.get_type() == "int" {
        let n = match val.unpack_i32() {
            Some(i) => i64::from(i),
            None => val
                .to_str()
                .parse::<i64>()
                .map_err(|_| "integer exceeds 64-bit cap".to_owned())?,
        };
        spend(budget, 20)?;
        return Ok(Json::from(n));
    }
    if val.get_type() == "float" {
        let f = val
            .to_str()
            .parse::<f64>()
            .map_err(|_| "non-finite float is not allowed".to_owned())?;
        if !f.is_finite() {
            return Err("non-finite float is not allowed".into());
        }
        spend(budget, 24)?;
        return Ok(Json::from(f));
    }
    if let Some(s) = val.unpack_str() {
        spend(budget, s.len().saturating_add(2))?;
        return Ok(Json::String(s.to_owned()));
    }
    to_json_container(val, depth, budget)
}

fn to_json_container(val: Value<'_>, depth: usize, budget: &mut usize) -> Result<Json, String> {
    let next = depth.saturating_add(1);
    if let Some(list) = ListRef::from_value(val) {
        spend(budget, 2)?;
        let mut out = Vec::with_capacity(list.len());
        for item in list.iter() {
            out.push(to_json_inner(item, next, budget)?);
        }
        return Ok(Json::Array(out));
    }
    if let Some(tuple) = TupleRef::from_value(val) {
        spend(budget, 2)?;
        let mut out = Vec::with_capacity(tuple.len());
        for item in tuple.iter() {
            out.push(to_json_inner(item, next, budget)?);
        }
        return Ok(Json::Array(out));
    }
    if let Some(dict) = DictRef::from_value(val) {
        spend(budget, 2)?;
        let mut map = Map::new();
        for (k, v) in dict.iter() {
            let key = k.unpack_str().map(str::to_owned).ok_or_else(|| {
                format!(
                    "dict key must be string for host value, got {}",
                    k.get_type()
                )
            })?;
            spend(budget, key.len().saturating_add(3))?;
            map.insert(key, to_json_inner(v, next, budget)?);
        }
        return Ok(Json::Object(map));
    }
    if let Some(st) = StructRef::from_value(val) {
        spend(budget, 2)?;
        let mut map = Map::new();
        for (k, v) in st.iter() {
            spend(budget, k.len().saturating_add(3))?;
            map.insert(k.as_str().to_owned(), to_json_inner(v, next, budget)?);
        }
        return Ok(Json::Object(map));
    }
    Err(format!(
        "value of type `{}` cannot be handed to host",
        val.get_type()
    ))
}

fn format_ordered(
    val: Value<'_>,
    depth: usize,
    out: &mut String,
    budget: &mut usize,
) -> Result<(), String> {
    if depth > MAX_VALUE_DEPTH {
        return Err("value nesting exceeds maximum depth".into());
    }
    if let Some(marker) = as_marker(val) {
        let label = format!("planned #{}", marker.id);
        if depth == 0 {
            spend(budget, label.len())?;
            out.push_str(&label);
        } else {
            let q = format!("\"{label}\"");
            spend(budget, q.len())?;
            out.push_str(&q);
        }
        return Ok(());
    }
    if let Some(s) = val.unpack_str() {
        if depth == 0 {
            spend(budget, s.len())?;
            out.push_str(s);
        } else {
            let q = serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_owned());
            spend(budget, q.len())?;
            out.push_str(&q);
        }
        return Ok(());
    }
    if val.is_none() || val.unpack_bool().is_some() || matches!(val.get_type(), "int" | "float") {
        let s = if val.is_none() {
            "None".to_owned()
        } else {
            val.to_str()
        };
        spend(budget, s.len())?;
        out.push_str(&s);
        return Ok(());
    }
    format_container(val, depth, out, budget)
}

fn format_seq<'v>(
    items: impl Iterator<Item = Value<'v>>,
    next: usize,
    out: &mut String,
    budget: &mut usize,
) -> Result<(), String> {
    spend(budget, 2)?;
    out.push('[');
    for (i, item) in items.enumerate() {
        if i > 0 {
            spend(budget, 2)?;
            out.push_str(", ");
        }
        format_ordered(item, next, out, budget)?;
    }
    out.push(']');
    Ok(())
}

fn format_container(
    val: Value<'_>,
    depth: usize,
    out: &mut String,
    budget: &mut usize,
) -> Result<(), String> {
    let next = depth.saturating_add(1);
    if let Some(list) = ListRef::from_value(val) {
        return format_seq(list.iter(), next, out, budget);
    }
    if let Some(tuple) = TupleRef::from_value(val) {
        return format_seq(tuple.iter(), next, out, budget);
    }
    if let Some(dict) = DictRef::from_value(val) {
        spend(budget, 2)?;
        out.push('{');
        for (i, (k, v)) in dict.iter().enumerate() {
            if i > 0 {
                spend(budget, 2)?;
                out.push_str(", ");
            }
            format_ordered(k, next, out, budget)?;
            spend(budget, 2)?;
            out.push_str(": ");
            format_ordered(v, next, out, budget)?;
        }
        out.push('}');
        return Ok(());
    }
    if let Some(st) = StructRef::from_value(val) {
        spend(budget, 2)?;
        out.push('{');
        for (i, (k, v)) in st.iter().enumerate() {
            if i > 0 {
                spend(budget, 2)?;
                out.push_str(", ");
            }
            let q = serde_json::to_string(k.as_str()).unwrap_or_else(|_| "\"\"".to_owned());
            spend(budget, q.len().saturating_add(2))?;
            out.push_str(&q);
            out.push_str(": ");
            format_ordered(v, next, out, budget)?;
        }
        out.push('}');
        return Ok(());
    }
    Err(format!(
        "value of type `{}` cannot be formatted",
        val.get_type()
    ))
}

/// Allocate a JSON look answer onto the Starlark heap (objects become structs).
pub fn json_to_starlark<'v>(v: &Json, heap: Heap<'v>) -> Value<'v> {
    match v {
        Json::Null => Value::new_none(),
        Json::Bool(b) => Value::new_bool(*b),
        Json::Number(n) => {
            if let Some(i) = n.as_i64() {
                heap.alloc(i)
            } else if let Some(f) = n.as_f64() {
                heap.alloc(f)
            } else {
                heap.alloc(n.to_string())
            }
        }
        Json::String(s) => heap.alloc(s.as_str()),
        Json::Array(items) => {
            let vals: Vec<Value<'v>> = items.iter().map(|i| json_to_starlark(i, heap)).collect();
            heap.alloc(vals)
        }
        Json::Object(map) => {
            let entries: Vec<(&str, Value<'v>)> = map
                .iter()
                .map(|(k, val)| (k.as_str(), json_to_starlark(val, heap)))
                .collect();
            heap.alloc(AllocStruct(entries))
        }
    }
}

/// Detect pointer-like hex addresses (`0x` followed by >= 8 hex digits) so no
/// printed or returned Starlark value can ever leak host memory addresses.
pub fn has_pointer_address(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i: usize = 0;
    while i.saturating_add(10) <= bytes.len() {
        if bytes[i] == b'0' && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j].is_ascii_hexdigit() {
                j += 1;
            }
            if j - (i + 2) >= 8 {
                return true;
            }
            i = j;
            continue;
        }
        i += 1;
    }
    false
}
