//! Hermetic Starlark builtins for `compose` (#1863, #1864).
//!
//! Registered directly via `GlobalsBuilder::set_function` (zero proc-macro
//! `inventory` constructors, zero `unsafe`). Exposes `read`, `search`, and
//! read-only `kb` plus explicit line-numbered refusal stubs for every
//! non-look tool.
use super::bounds::anyhow_msg;
use super::guest::{call_host_look, current_line};
use super::value::json_to_starlark;
use serde_json::{Map, Value as Json, json};
use starlark::__derive_refs::components::NativeCallableComponents;
use starlark::__derive_refs::param_spec::NativeCallableParamSpec;
use starlark::environment::{Globals, GlobalsBuilder};
use starlark::eval::{Arguments, Evaluator, ParametersSpec};
use starlark::typing::Ty;
use starlark::values::{FrozenValue, Value};

/// Non-look tools refused with exact line numbers inside `compose`.
const FORBIDDEN_TOOLS: &[&str] = &[
    "edit",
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
        obj.insert("pattern".into(), json!(unpack_str_arg(*first, "pattern")?));
    }
    for (k, v) in named {
        if v.is_none() {
            continue;
        }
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
    let line = unpack_str_arg(line_val, "line")?;
    let val = call_host_look(eval, "kb", json!({"line": line}))?;
    Ok(eval.heap().alloc(val.as_str().unwrap_or_default()))
}

fn fn_forbidden<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    sig: &ParametersSpec<FrozenValue>,
    _args: &Arguments<'v, '_>,
) -> starlark::Result<Value<'v>> {
    let full = sig.signature();
    let name = full.split('(').next().unwrap_or("tool");
    let line = current_line(eval);
    let hint = if name == "edit" {
        "next: return what you found and call `edit` in your next response"
    } else {
        "next: end the script and call that tool in your next response"
    };
    Err(starlark::Error::new_other(anyhow_msg(&format!(
        "line {line}: `{name}` is not offered in compose (a script only looks: read, search, read-only kb); {hint}"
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
/// no clock, no random) plus `read`, `search`, `kb`, and forbidden-tool stubs.
pub fn globals() -> Globals {
    let mut builder = GlobalsBuilder::standard();
    register_fn(&mut builder, "read", fn_read);
    register_fn(&mut builder, "search", fn_search);
    register_fn(&mut builder, "kb", fn_kb);
    for name in FORBIDDEN_TOOLS {
        register_fn(&mut builder, name, fn_forbidden);
    }
    builder.build()
}
