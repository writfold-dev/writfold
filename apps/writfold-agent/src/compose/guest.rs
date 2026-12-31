//! Hermetic Starlark guest evaluator (#1863, #1864, #1865).
//!
//! Runs a parsed Starlark script inside a bounded `Evaluator` using the
//! hermetic globals from [`super::builtins`], AST-guided marker guards from
//! [`super::marker`], and a safe per-thread host bridge (zero `unsafe`, zero
//! `thread_local!`).
use super::bounds::{
    Bounds, MAX_CALLSTACK, MeterState, StepMeter, anyhow_msg, extract_starlark_error,
    has_pointer_address, parse_script, serialize_value,
};
use super::builtins::globals;
use super::marker::guard_markers;
use serde_json::Value as Json;
use starlark::PrintHandler;
use starlark::environment::Module;
use starlark::eval::{BeforeStmtFunc, Evaluator};
use starlark::values::Value;
use std::sync::Mutex;
use std::thread::ThreadId;

/// One look requested by the Starlark script.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LookRequest {
    pub line: u32,
    pub tool: String,
    pub args: Json,
}

/// Answer returned from the host (or test stub) for one look.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LookResponse {
    Ok { value: Json, bytes: usize },
    Error(String),
    Stopped(String),
}

/// One in-memory edit planned by the Starlark script (#1865).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EditRequest {
    pub line: u32,
    pub args: Json,
}

/// Answer returned from the host for one `edit(...)` call.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EditResponse {
    Planned(u64),
    Error(String),
    Stopped(String),
}

/// Final outcome of evaluating one Starlark script.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EvalOutcome {
    Done {
        looks: usize,
        result: Json,
        result_text: String,
        steps: u64,
        bytes: usize,
    },
    Error {
        looks: usize,
        line: u32,
        message: String,
    },
    Stopped {
        looks: usize,
        reason: String,
    },
}

struct HostBridge {
    looks: usize,
    total_bytes: usize,
    bounds: Bounds,
    stopped: Option<String>,
    on_look: Box<dyn FnMut(LookRequest) -> LookResponse + Send>,
    on_edit: Box<dyn FnMut(EditRequest) -> EditResponse + Send>,
}

/// Per-thread bridge registry (safe `Mutex`, zero `unsafe`, thread-isolated for
/// concurrent unit tests).
static BRIDGES: Mutex<Vec<(ThreadId, HostBridge)>> = Mutex::new(Vec::new());

struct BridgeGuard(ThreadId);

impl Drop for BridgeGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = BRIDGES.lock() {
            guard.retain(|(id, _)| *id != self.0);
        }
    }
}

struct QuietPrint;

impl PrintHandler for QuietPrint {
    fn println(&self, text: &str) -> starlark::Result<()> {
        if has_pointer_address(text) {
            return Err(starlark::Error::new_other(anyhow_msg(
                "printed value contains a memory address",
            )));
        }
        Ok(())
    }
}

pub(super) fn current_line(eval: &Evaluator<'_, '_, '_>) -> u32 {
    eval.call_stack_top_location()
        .map(|loc| loc.resolve_span().begin.line.saturating_add(1))
        .and_then(|l| u32::try_from(l).ok())
        .unwrap_or(1)
}

pub(super) fn call_host_look(
    eval: &Evaluator<'_, '_, '_>,
    tool: &str,
    args: Json,
) -> Result<Json, starlark::Error> {
    let line = current_line(eval);
    let args_len = args.to_string().len();
    let tid = std::thread::current().id();
    let Ok(mut guard) = BRIDGES.lock() else {
        return Err(starlark::Error::new_other(anyhow_msg(
            "compose bridge lock poisoned",
        )));
    };
    let Some((_, bridge)) = guard.iter_mut().find(|(id, _)| *id == tid) else {
        return Err(starlark::Error::new_other(anyhow_msg(
            "compose host bridge is not active",
        )));
    };
    if args_len > bridge.bounds.max_value_bytes {
        return Err(starlark::Error::new_other(anyhow_msg(&format!(
            "line {line}: `{tool}` arguments exceed value byte cap"
        ))));
    }
    if bridge.looks >= bridge.bounds.max_looks {
        let reason = format!("exceeded limit of {} looks", bridge.bounds.max_looks);
        bridge.stopped = Some(reason.clone());
        return Err(starlark::Error::new_other(anyhow_msg(&reason)));
    }
    bridge.looks = bridge.looks.saturating_add(1);
    let req = LookRequest {
        line,
        tool: tool.to_owned(),
        args,
    };
    match (bridge.on_look)(req) {
        LookResponse::Ok { value, bytes } => {
            if bytes > bridge.bounds.max_value_bytes {
                return Err(starlark::Error::new_other(anyhow_msg(&format!(
                    "line {line}: `{tool}` answer ({bytes} bytes) exceeds per-value cap ({} bytes)",
                    bridge.bounds.max_value_bytes
                ))));
            }
            let next_total = bridge.total_bytes.saturating_add(bytes);
            if next_total > bridge.bounds.max_total_look_bytes {
                let reason = format!(
                    "exceeded {} byte total look-answer limit",
                    bridge.bounds.max_total_look_bytes
                );
                bridge.stopped = Some(reason.clone());
                return Err(starlark::Error::new_other(anyhow_msg(&reason)));
            }
            bridge.total_bytes = next_total;
            Ok(value)
        }
        LookResponse::Error(msg) => {
            let text = if msg.starts_with("line ") {
                msg
            } else {
                format!("line {line}: {msg}")
            };
            Err(starlark::Error::new_other(anyhow_msg(&text)))
        }
        LookResponse::Stopped(reason) => {
            bridge.stopped = Some(reason.clone());
            Err(starlark::Error::new_other(anyhow_msg(&reason)))
        }
    }
}

pub(super) fn call_host_edit(
    eval: &Evaluator<'_, '_, '_>,
    args: Json,
) -> Result<u64, starlark::Error> {
    let line = current_line(eval);
    let args_len = args.to_string().len();
    let tid = std::thread::current().id();
    let Ok(mut guard) = BRIDGES.lock() else {
        return Err(starlark::Error::new_other(anyhow_msg(
            "compose bridge lock poisoned",
        )));
    };
    let Some((_, bridge)) = guard.iter_mut().find(|(id, _)| *id == tid) else {
        return Err(starlark::Error::new_other(anyhow_msg(
            "compose host bridge is not active",
        )));
    };
    if args_len > bridge.bounds.max_value_bytes {
        return Err(starlark::Error::new_other(anyhow_msg(&format!(
            "line {line}: `edit` arguments exceed value byte cap"
        ))));
    }
    match (bridge.on_edit)(EditRequest { line, args }) {
        EditResponse::Planned(id) => Ok(id),
        EditResponse::Error(msg) => {
            let text = if msg.starts_with("line ") {
                msg
            } else {
                format!("line {line}: {msg}")
            };
            Err(starlark::Error::new_other(anyhow_msg(&text)))
        }
        EditResponse::Stopped(reason) => {
            bridge.stopped = Some(reason.clone());
            Err(starlark::Error::new_other(anyhow_msg(&reason)))
        }
    }
}

/// Evaluate `source` under `bounds`, calling `on_look` at each look pause.
/// Any `edit(...)` receives a sequential marker stub (`#1`, `#2`, ...).
#[cfg(test)]
pub fn eval_script<F>(source: &str, bounds: Bounds, on_look: F) -> EvalOutcome
where
    F: FnMut(LookRequest) -> LookResponse + Send + 'static,
{
    let mut seq: u64 = 0;
    eval_script_with_edits(source, bounds, on_look, move |_req| {
        seq = seq.saturating_add(1);
        EditResponse::Planned(seq)
    })
}

/// Evaluate `source` under `bounds`, routing looks to `on_look` and in-memory
/// edits to `on_edit` (#1865).
pub fn eval_script_with_edits<F, E>(
    source: &str,
    bounds: Bounds,
    on_look: F,
    on_edit: E,
) -> EvalOutcome
where
    F: FnMut(LookRequest) -> LookResponse + Send + 'static,
    E: FnMut(EditRequest) -> EditResponse + Send + 'static,
{
    let ast = match parse_and_guard(source) {
        Ok(ast) => ast,
        Err((line, message)) => {
            return EvalOutcome::Error {
                looks: 0,
                line,
                message,
            };
        }
    };
    let globals = globals();
    let meter = MeterState::new(bounds);
    let tid = std::thread::current().id();
    let _guard = BridgeGuard(tid);
    if let Ok(mut guard) = BRIDGES.lock() {
        guard.retain(|(id, _)| *id != tid);
        guard.push((
            tid,
            HostBridge {
                looks: 0,
                total_bytes: 0,
                bounds,
                stopped: None,
                on_look: Box::new(on_look),
                on_edit: Box::new(on_edit),
            },
        ));
    }
    Module::with_temp_heap(|module| {
        let mut eval = Evaluator::new(&module);
        let _ = eval.set_max_callstack_size(MAX_CALLSTACK);
        let _ = eval.set_max_heap_size(bounds.max_heap_bytes);
        let _ = eval.set_max_tick_count(bounds.max_ticks);
        let deadline = meter.deadline;
        eval.set_check_cancelled(Box::new(move || std::time::Instant::now() > deadline));
        eval.set_print_handler(&QuietPrint);
        eval.before_stmt_for_dap(BeforeStmtFunc::from_dyn(Box::new(StepMeter {
            state: meter.clone(),
        })));
        let eval_res = eval.eval_module(ast, &globals);
        finish_eval(eval_res, tid, &meter, bounds)
    })
}

fn parse_and_guard(source: &str) -> Result<starlark::syntax::AstModule, (u32, String)> {
    let raw_ast = parse_script(source)?;
    let guarded = guard_markers(source, &raw_ast)?;
    if guarded == source {
        return Ok(raw_ast);
    }
    parse_script(&guarded)
}

fn finish_eval(
    eval_res: starlark::Result<Value<'_>>,
    tid: ThreadId,
    meter: &MeterState,
    bounds: Bounds,
) -> EvalOutcome {
    let (looks, total_bytes, stopped) = read_bridge_stats(tid);
    match eval_res {
        Ok(val) => {
            if let Some(reason) = stopped {
                return EvalOutcome::Stopped { looks, reason };
            }
            match serialize_value(val, bounds.max_return_bytes) {
                Ok((result, result_text)) => EvalOutcome::Done {
                    looks,
                    result,
                    result_text,
                    steps: meter.steps.get(),
                    bytes: total_bytes,
                },
                Err(message) => EvalOutcome::Error {
                    looks,
                    line: 1,
                    message,
                },
            }
        }
        Err(err) => {
            if let Some(reason) = stopped {
                return EvalOutcome::Stopped { looks, reason };
            }
            let (line, message) = extract_starlark_error(err);
            if is_bound_stop(&message) {
                return EvalOutcome::Stopped {
                    looks,
                    reason: message,
                };
            }
            EvalOutcome::Error {
                looks,
                line,
                message,
            }
        }
    }
}

fn read_bridge_stats(tid: ThreadId) -> (usize, usize, Option<String>) {
    BRIDGES
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .iter()
                .find(|(id, _)| *id == tid)
                .map(|(_, b)| (b.looks, b.total_bytes, b.stopped.clone()))
        })
        .unwrap_or((0, 0, None))
}

fn is_bound_stop(msg: &str) -> bool {
    msg.contains("step limit exceeded")
        || msg.contains("memory limit exceeded")
        || msg.contains("wall-clock timeout exceeded")
        || msg.contains("Heap size limit")
        || msg.contains("Heap memory limit")
        || msg.contains("Tick count limit")
        || msg.contains("Execution duration limit")
        || msg.contains("Cancelled")
        || msg.contains("script stopped")
}
