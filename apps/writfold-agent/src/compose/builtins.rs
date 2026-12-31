//! Hermetic Starlark builtins for `compose` (#1863, #1864, #1865).
//!
//! Registered directly via `GlobalsBuilder::set_function` (zero proc-macro
//! `inventory` constructors, zero `unsafe`). Exposes `read`, `search`,
//! read-only `kb`, in-memory `edit` (returning an opaque [`PlannedMarker`]),
//! marker guards, and explicit line-numbered refusal stubs for every
//! non-offered tool.
use super::bounds::anyhow_msg;
use super::guest::{call_host_edit, call_host_look, current_line};
use super::marker::{GUARD_FN, alloc_marker, as_marker, marker_error};
use super::value::{json_to_starlark, serialize_value};
use serde_json::{Map, Value as Json, json};
use starlark::__derive_refs::components::NativeCallableComponents;
use starlark::__derive_refs::param_spec::NativeCallableParamSpec;
use starlark::environment::{Globals, GlobalsBuilder};
use starlark::eval::{Arguments, Evaluator, ParametersSpec};
use starlark::typing::Ty;
use starlark::values::{FrozenValue, Value};

/// Tools refused with exact line numbers inside `compose` (#1865: `edit` is now offered).
const FORBIDDEN_TOOLS: &[&str] = &[
    "run",
    "mail",
    "publish",
    "report",
    "skill",
    "web",
    "spawn",
    "ask",
    "commit",
    "merge",
    "worktree",
    "push",
    "forward",
    "adopt",
    "deliver",
    "task",
    "wait",
    "stop",
    "hand_over",
    "compose",
];

fn unpack_str_arg(val: Value<'_>, name: &str) -> starlark::Result<String> {
    val.unpack_str().map(str::to_owned).ok_or_else(|| {
        starlark::Error::new_other(anyhow_msg(&format!("`{name}` must be a string")))
    })
}

fn reject_marker(eval: &Evaluator<'_, '_, '_>, val: Value<'_>) -> starlark::Result<()> {
    if let Some(marker) = as_marker(val) {
        let line = current_line(eval);
        return Err(starlark::Error::new_other(anyhow_msg(&marker_error(
            line, marker.id,
        ))));
    }
    Ok(())
}

fn fn_no_marker<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let val = args.positions(eval.heap())?.next().unwrap_or_default();
    reject_marker(eval, val)?;
    Ok(val)
}

fn fn_bool<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let Some(val) = args.positions(eval.heap())?.next() else {
        return Ok(Value::new_bool(false));
    };
    reject_marker(eval, val)?;
    Ok(Value::new_bool(val.to_bool()))
}

fn fn_all<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let val = args
        .positions(eval.heap())?
        .next()
        .ok_or_else(|| starlark::Error::new_other(anyhow_msg("all: missing argument")))?;
    reject_marker(eval, val)?;
    for item in val.iterate(eval.heap())? {
        reject_marker(eval, item)?;
        if !item.to_bool() {
            return Ok(Value::new_bool(false));
        }
    }
    Ok(Value::new_bool(true))
}

fn fn_any<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let val = args
        .positions(eval.heap())?
        .next()
        .ok_or_else(|| starlark::Error::new_other(anyhow_msg("any: missing argument")))?;
    reject_marker(eval, val)?;
    for item in val.iterate(eval.heap())? {
        reject_marker(eval, item)?;
        if item.to_bool() {
            return Ok(Value::new_bool(true));
        }
    }
    Ok(Value::new_bool(false))
}

fn fn_len<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let val = args
        .positions(eval.heap())?
        .next()
        .ok_or_else(|| starlark::Error::new_other(anyhow_msg("len: missing argument")))?;
    reject_marker(eval, val)?;
    Ok(eval.heap().alloc(val.length()?))
}

fn fn_getattr<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let pos: Vec<Value<'v>> = args.positions(eval.heap())?.collect();
    let obj = pos
        .first()
        .copied()
        .ok_or_else(|| starlark::Error::new_other(anyhow_msg("getattr: missing object")))?;
    reject_marker(eval, obj)?;
    let attr = pos
        .get(1)
        .copied()
        .ok_or_else(|| starlark::Error::new_other(anyhow_msg("getattr: missing attribute")))?;
    let name = unpack_str_arg(attr, "attribute")?;
    match obj.get_attr(&name, eval.heap())? {
        Some(v) => Ok(v),
        None => match pos.get(2).copied() {
            Some(default) => Ok(default),
            None => Err(starlark::Error::new_other(anyhow_msg(&format!(
                "object of type `{}` has no attribute `{name}`",
                obj.get_type()
            )))),
        },
    }
}

fn fn_hasattr<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let pos: Vec<Value<'v>> = args.positions(eval.heap())?.collect();
    let obj = pos
        .first()
        .copied()
        .ok_or_else(|| starlark::Error::new_other(anyhow_msg("hasattr: missing object")))?;
    reject_marker(eval, obj)?;
    let attr = pos
        .get(1)
        .copied()
        .ok_or_else(|| starlark::Error::new_other(anyhow_msg("hasattr: missing attribute")))?;
    let name = unpack_str_arg(attr, "attribute")?;
    Ok(Value::new_bool(obj.has_attr(&name, eval.heap())))
}

fn fn_read<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let pos: Vec<Value<'v>> = args.positions(eval.heap())?.collect();
    let named = args.names_map()?;
    let mut obj = Map::new();
    let path_val = pos
        .first()
        .copied()
        .or_else(|| {
            named
                .iter()
                .find(|(k, _)| k.as_str() == "path")
                .map(|(_, v)| *v)
        })
        .ok_or_else(|| starlark::Error::new_other(anyhow_msg("read: missing `path` argument")))?;
    reject_marker(eval, path_val)?;
    obj.insert("path".into(), json!(unpack_str_arg(path_val, "path")?));
    let range_val = pos.get(1).copied().or_else(|| {
        named
            .iter()
            .find(|(k, _)| k.as_str() == "range")
            .map(|(_, v)| *v)
    });
    if let Some(rv) = range_val
        && !rv.is_none()
    {
        reject_marker(eval, rv)?;
        obj.insert("range".into(), json!(unpack_str_arg(rv, "range")?));
    }
    let val = call_host_look(eval, "read", Json::Object(obj))?;
    Ok(eval.heap().alloc(val.as_str().unwrap_or_default()))
}

fn fn_search<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let pos: Vec<Value<'v>> = args.positions(eval.heap())?.collect();
    let named = args.names_map()?;
    let mut obj = Map::new();
    if let Some(first) = pos.first()
        && !first.is_none()
    {
        reject_marker(eval, *first)?;
        obj.insert("pattern".into(), json!(unpack_str_arg(*first, "pattern")?));
    }
    for (k, v) in named {
        if v.is_none() {
            continue;
        }
        reject_marker(eval, v)?;
        let key = k.as_str();
        match key {
            "pattern" | "paths" | "path" | "glob" => {
                obj.insert(key.to_owned(), json!(unpack_str_arg(v, key)?));
            }
            "limit" | "offset" => {
                let n = v.unpack_i32().ok_or_else(|| {
                    starlark::Error::new_other(anyhow_msg(&format!(
                        "search: `{key}` must be an int"
                    )))
                })?;
                obj.insert(key.to_owned(), json!(n));
            }
            "regex" => {
                let b = v.unpack_bool().ok_or_else(|| {
                    starlark::Error::new_other(anyhow_msg("search: `regex` must be a bool"))
                })?;
                obj.insert(key.to_owned(), json!(b));
            }
            other => {
                return Err(starlark::Error::new_other(anyhow_msg(&format!(
                    "search: unknown argument `{other}`"
                ))));
            }
        }
    }
    let val = call_host_look(eval, "search", Json::Object(obj))?;
    Ok(json_to_starlark(&val, eval.heap()))
}

fn fn_kb<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let pos: Vec<Value<'v>> = args.positions(eval.heap())?.collect();
    let named = args.names_map()?;
    let line_val = pos
        .first()
        .copied()
        .or_else(|| {
            named
                .iter()
                .find(|(k, _)| k.as_str() == "line")
                .map(|(_, v)| *v)
        })
        .ok_or_else(|| starlark::Error::new_other(anyhow_msg("kb: missing `line` argument")))?;
    reject_marker(eval, line_val)?;
    let line = unpack_str_arg(line_val, "line")?;
    let val = call_host_look(eval, "kb", json!({"line": line}))?;
    Ok(eval.heap().alloc(val.as_str().unwrap_or_default()))
}

fn fn_edit<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    _sig: &ParametersSpec<FrozenValue>,
    args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let pos: Vec<Value<'v>> = args.positions(eval.heap())?.collect();
    let named = args.names_map()?;
    let mut obj = Map::new();
    if let Some(first) = pos.first()
        && !first.is_none()
    {
        reject_marker(eval, *first)?;
        obj.insert("path".into(), json!(unpack_str_arg(*first, "path")?));
    }
    for (k, v) in named {
        if v.is_none() {
            continue;
        }
        reject_marker(eval, v)?;
        let key = k.as_str();
        match key {
            "path" | "before" | "after" | "create" | "write" | "move" => {
                obj.insert(key.to_owned(), json!(unpack_str_arg(v, key)?));
            }
            "delete" => {
                let b = v.unpack_bool().ok_or_else(|| {
                    starlark::Error::new_other(anyhow_msg("edit: `delete` must be a bool"))
                })?;
                obj.insert(key.to_owned(), json!(b));
            }
            "edits" | "changes" => {
                let (val_json, _) = serialize_value(v, super::bounds::MAX_VALUE_BYTES)
                    .map_err(|e| starlark::Error::new_other(anyhow_msg(&format!("edit: {e}"))))?;
                obj.insert(key.to_owned(), val_json);
            }
            other => {
                return Err(starlark::Error::new_other(anyhow_msg(&format!(
                    "edit: unknown argument `{other}`"
                ))));
            }
        }
    }
    let id = call_host_edit(eval, Json::Object(obj))?;
    Ok(alloc_marker(eval.heap(), id))
}

fn fn_forbidden<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    sig: &ParametersSpec<FrozenValue>,
    _args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let full = sig.signature();
    let name = full.split('(').next().unwrap_or("tool");
    let line = current_line(eval);
    Err(starlark::Error::new_other(anyhow_msg(&format!(
        "line {line}: `{name}` is not offered in compose (only read, search, read-only kb, and edit); next: end the script and call that tool in your next response"
    ))))
}

fn register_fn(
    builder: &mut GlobalsBuilder,
    name: &str,
    func: for<'v> fn(
        &mut Evaluator<'v, '_, '_>,
        &ParametersSpec<FrozenValue>,
        &Arguments<'v, '_>,
    ) -> starlark::Result<Value<'v>>,
) {
    let components = NativeCallableComponents {
        speculative_exec_safe: false,
        rust_docstring: None,
        param_spec: NativeCallableParamSpec::for_arguments(),
        return_type: Ty::any(),
    };
    let sig = ParametersSpec::new_parts(name, [], [], true, [], true);
    builder.set_function(name, components, sig, None, None, None, func);
}

/// Hermetic globals: Starlark standard library (pure, deterministic, no I/O,
/// no clock, no random) plus `read`, `search`, `kb`, `edit`, marker guards,
/// and forbidden-tool stubs.
pub fn globals() -> Globals {
    let mut builder = GlobalsBuilder::standard();
    register_fn(&mut builder, GUARD_FN, fn_no_marker);
    register_fn(&mut builder, "bool", fn_bool);
    register_fn(&mut builder, "all", fn_all);
    register_fn(&mut builder, "any", fn_any);
    register_fn(&mut builder, "len", fn_len);
    register_fn(&mut builder, "getattr", fn_getattr);
    register_fn(&mut builder, "hasattr", fn_hasattr);
    register_fn(&mut builder, "read", fn_read);
    register_fn(&mut builder, "search", fn_search);
    register_fn(&mut builder, "kb", fn_kb);
    register_fn(&mut builder, "edit", fn_edit);
    for name in FORBIDDEN_TOOLS {
        register_fn(&mut builder, name, fn_forbidden);
    }
    builder.build()
}
