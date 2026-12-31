//! Hermetic bounds for the Starlark guest (#1863):
//! - Steps charged by the byte (`1 + delta_heap_bytes / 32`) plus bytecode tick cap
//! - 64-bit signed integer cap (`i64::MIN..=i64::MAX`)
//! - Per-value byte cap and 4 MiB total look-answer cap
//! - Starlark dialect with no `load`, `import`, `while`, `try`, or `class`
use super::value::check_int_cap;
use serde_json::Value as Json;
use starlark::codemap::FileSpanRef;
use starlark::eval::{BeforeStmtFuncDyn, Evaluator};
use starlark::syntax::{AstModule, Dialect, DialectTypes};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub use super::value::{has_pointer_address, serialize_value};

/// Default and maximum number of looks one script may perform.
pub const DEFAULT_LOOKS: usize = 40;
pub const MAX_LOOKS: usize = 200;
/// Total look-answer bytes across one script (4 MiB).
pub const MAX_TOTAL_LOOK_BYTES: usize = 4 * 1024 * 1024;
/// Maximum serialized byte size of one value handed to or from the host (512 KiB).
pub const MAX_VALUE_BYTES: usize = 512 * 1024;
/// Maximum serialized byte size of the script's final return value (64 KiB).
pub const MAX_RETURN_BYTES: usize = 64 * 1024;
/// Default byte-weighted step budget (`1 + delta_heap_bytes / 32` per statement).
pub const DEFAULT_MAX_STEPS: u64 = 500_000;
/// Default bytecode tick cap (loop backedges + function calls).
pub const DEFAULT_MAX_TICKS: u64 = 200_000;
/// Default Starlark heap limit inside the guest (32 MiB).
pub const DEFAULT_MAX_HEAP_BYTES: usize = 32 * 1024 * 1024;
/// Default worker virtual address space limit (512 MiB; enough for Rust runtime + 32 MiB heap).
pub const DEFAULT_WORKER_MEMORY_BYTES: u64 = 512 * 1024 * 1024;
/// Default wall-clock limit for one script (30 s).
pub const DEFAULT_WALL_TIMEOUT_MS: u64 = 30_000;
/// Maximum recursion callstack depth.
pub const MAX_CALLSTACK: usize = 64;
/// Byte divisor when charging heap growth against the step budget.
pub const STEP_BYTES_UNIT: usize = 32;

/// Configurable guest execution bounds (defaults match the RFC).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Bounds {
    pub max_looks: usize,
    pub max_total_look_bytes: usize,
    pub max_value_bytes: usize,
    pub max_return_bytes: usize,
    pub max_steps: u64,
    pub max_ticks: u64,
    pub max_heap_bytes: usize,
    pub worker_memory_bytes: u64,
    pub wall_timeout_ms: u64,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            max_looks: DEFAULT_LOOKS,
            max_total_look_bytes: MAX_TOTAL_LOOK_BYTES,
            max_value_bytes: MAX_VALUE_BYTES,
            max_return_bytes: MAX_RETURN_BYTES,
            max_steps: DEFAULT_MAX_STEPS,
            max_ticks: DEFAULT_MAX_TICKS,
            max_heap_bytes: DEFAULT_MAX_HEAP_BYTES,
            worker_memory_bytes: DEFAULT_WORKER_MEMORY_BYTES,
            wall_timeout_ms: DEFAULT_WALL_TIMEOUT_MS,
        }
    }
}

impl Bounds {
    pub fn with_looks(looks: usize) -> Self {
        Self {
            max_looks: looks.clamp(1, MAX_LOOKS),
            ..Self::default()
        }
    }

    pub fn to_json(self) -> Json {
        serde_json::json!({
            "max_looks": self.max_looks,
            "max_total_look_bytes": self.max_total_look_bytes,
            "max_value_bytes": self.max_value_bytes,
            "max_return_bytes": self.max_return_bytes,
            "max_steps": self.max_steps,
            "max_ticks": self.max_ticks,
            "max_heap_bytes": self.max_heap_bytes,
            "worker_memory_bytes": self.worker_memory_bytes,
            "wall_timeout_ms": self.wall_timeout_ms,
        })
    }

    pub fn from_json(v: &Json) -> Self {
        let d = Self::default();
        let u = |k: &str, def: usize| {
            v[k].as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(def)
        };
        let u64v = |k: &str, def: u64| v[k].as_u64().unwrap_or(def);
        Self {
            max_looks: u("max_looks", d.max_looks).clamp(1, MAX_LOOKS),
            max_total_look_bytes: u("max_total_look_bytes", d.max_total_look_bytes),
            max_value_bytes: u("max_value_bytes", d.max_value_bytes),
            max_return_bytes: u("max_return_bytes", d.max_return_bytes),
            max_steps: u64v("max_steps", d.max_steps).max(1),
            max_ticks: u64v("max_ticks", d.max_ticks).max(1),
            max_heap_bytes: u("max_heap_bytes", d.max_heap_bytes).max(65_536),
            worker_memory_bytes: u64v("worker_memory_bytes", d.worker_memory_bytes),
            wall_timeout_ms: u64v("wall_timeout_ms", d.wall_timeout_ms).max(100),
        }
    }
}

/// The hermetic Starlark dialect: standard Starlark with top-level statements
/// and f-strings enabled, and `load` disabled. Starlark itself has no `while`,
/// `try`/`except`, `class`, `import`, or `async`.
pub fn dialect() -> Dialect {
    Dialect {
        enable_def: true,
        enable_lambda: true,
        enable_load: false,
        enable_load_reexport: false,
        enable_keyword_only_arguments: true,
        enable_positional_only_arguments: false,
        enable_types: DialectTypes::Disable,
        enable_f_strings: true,
        enable_top_level_stmt: true,
        ..Dialect::Standard
    }
}

/// Reject integer literals beyond 64-bit signed range before execution.
pub fn validate_source_literals(source: &str) -> Result<(), (u32, String)> {
    for (idx, line) in source.lines().enumerate() {
        let line_no = u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX);
        check_line_ints(line, line_no)?;
    }
    Ok(())
}

fn check_line_ints(line: &str, line_no: u32) -> Result<(), (u32, String)> {
    let bytes = line.as_bytes();
    let mut i: usize = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'#' {
            break;
        }
        if b == b'"' || b == b'\'' {
            i = skip_quoted(bytes, i, b);
            continue;
        }
        if b.is_ascii_digit() && (i == 0 || !is_ident_char(bytes[i - 1])) {
            let end = scan_token_end(bytes, i);
            let token = &line[i..end];
            if !token.contains('.') && exceeds_i64_literal(token) {
                return Err((
                    line_no,
                    format!("integer literal `{token}` exceeds 64-bit cap"),
                ));
            }
            i = end;
            continue;
        }
        i = i.saturating_add(1);
    }
    Ok(())
}

fn skip_quoted(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut i = start.saturating_add(1);
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = i.saturating_add(2);
            continue;
        }
        if bytes[i] == quote {
            return i.saturating_add(1);
        }
        i = i.saturating_add(1);
    }
    bytes.len()
}

fn scan_token_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i = i.saturating_add(1);
    }
    i
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'.'
}

fn exceeds_i64_literal(raw: &str) -> bool {
    let cleaned: String = raw.chars().filter(|c| *c != '_').collect();
    if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        return i64::from_str_radix(hex, 16).is_err();
    }
    if let Some(bin) = cleaned
        .strip_prefix("0b")
        .or_else(|| cleaned.strip_prefix("0B"))
    {
        return i64::from_str_radix(bin, 2).is_err();
    }
    if let Some(oct) = cleaned
        .strip_prefix("0o")
        .or_else(|| cleaned.strip_prefix("0O"))
    {
        return i64::from_str_radix(oct, 8).is_err();
    }
    cleaned.bytes().all(|b| b.is_ascii_digit()) && cleaned.parse::<i64>().is_err()
}

/// Parse Starlark source under the hermetic dialect and validate literal caps.
pub fn parse_script(source: &str) -> Result<AstModule, (u32, String)> {
    validate_source_literals(source)?;
    AstModule::parse("script.star", source.to_owned(), &dialect()).map_err(extract_starlark_error)
}

/// Extract `(line_number, message)` from a `starlark::Error`.
pub fn extract_starlark_error(err: starlark::Error) -> (u32, String) {
    let line = err
        .span()
        .map(|s| s.resolve_span().begin.line.saturating_add(1))
        .and_then(|l| u32::try_from(l).ok())
        .unwrap_or(1);
    let msg = err.without_diagnostic().to_string();
    (line, msg)
}

/// Shared step/byte counter updated by [`StepMeter`] on every statement.
#[derive(Clone)]
pub struct MeterState {
    pub steps: Rc<Cell<u64>>,
    pub last_peak: Rc<Cell<usize>>,
    pub stopped: Rc<Cell<bool>>,
    pub bounds: Bounds,
    pub deadline: Instant,
}

impl MeterState {
    pub fn new(bounds: Bounds) -> Self {
        Self {
            steps: Rc::new(Cell::new(0)),
            last_peak: Rc::new(Cell::new(0)),
            stopped: Rc::new(Cell::new(false)),
            bounds,
            deadline: Instant::now() + Duration::from_millis(bounds.wall_timeout_ms),
        }
    }

    pub fn charge_bytes(&self, bytes: usize) -> Result<(), String> {
        let add = 1_u64.saturating_add((bytes / STEP_BYTES_UNIT) as u64);
        let total = self.steps.get().saturating_add(add);
        self.steps.set(total);
        if total > self.bounds.max_steps {
            return Err(format!(
                "step limit exceeded ({total} > {} byte-weighted steps)",
                self.bounds.max_steps
            ));
        }
        Ok(())
    }
}

/// Statement hook enforcing byte-weighted steps, heap cap, wall-clock timeout,
/// and 64-bit integer cap on every Starlark statement.
pub struct StepMeter {
    pub state: MeterState,
}

impl<'e> BeforeStmtFuncDyn<'e> for StepMeter {
    fn call<'v>(
        &mut self,
        _span: FileSpanRef,
        _continued: bool,
        eval: &mut Evaluator<'v, '_, 'e>,
    ) -> starlark::Result<()> {
        if self.state.stopped.get() {
            return Err(starlark::Error::new_other(anyhow_msg("script stopped")));
        }
        if Instant::now() > self.state.deadline {
            return Err(starlark::Error::new_other(anyhow_msg(
                "wall-clock timeout exceeded",
            )));
        }
        let peak = eval.heap().peak_allocated_bytes();
        if peak > self.state.bounds.max_heap_bytes {
            return Err(starlark::Error::new_other(anyhow_msg(&format!(
                "memory limit exceeded ({peak} > {} bytes)",
                self.state.bounds.max_heap_bytes
            ))));
        }
        let prev = self.state.last_peak.get();
        let delta = peak.saturating_sub(prev);
        if peak > prev {
            self.state.last_peak.set(peak);
        }
        if let Err(msg) = self.state.charge_bytes(delta) {
            return Err(starlark::Error::new_other(anyhow_msg(&msg)));
        }
        for (name, _) in eval.module().names_and_visibilities() {
            if let Some(val) = eval.module().get(name.as_str())
                && let Err(msg) = check_int_cap(val, 0)
            {
                return Err(starlark::Error::new_other(anyhow_msg(&msg)));
            }
        }
        Ok(())
    }
}

pub(crate) fn anyhow_msg(msg: &str) -> std::io::Error {
    std::io::Error::other(msg.to_owned())
}
