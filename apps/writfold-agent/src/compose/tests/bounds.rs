//! Step 0 (#1863) hermetic bounds tests for the Starlark guest and worker.
use crate::compose::bounds::{Bounds, has_pointer_address};
use crate::compose::guest::{EvalOutcome, LookRequest, LookResponse, eval_script};
use serde_json::json;

fn stub_none(_req: LookRequest) -> LookResponse {
    LookResponse::Error("no stub".into())
}

#[test]
fn steps_charged_by_the_byte_penalize_large_allocations() -> Result<(), String> {
    let small = eval_script(
        "s = 'a'\nfor i in range(10):\n    s = s + 'a'\nlen(s)",
        Bounds::default(),
        stub_none,
    );
    let large = eval_script(
        "s = 'a' * 4096\nfor i in range(10):\n    s = s + ('b' * 4096)\nlen(s)",
        Bounds::default(),
        stub_none,
    );
    let (EvalOutcome::Done { steps: s_small, .. }, EvalOutcome::Done { steps: s_large, .. }) =
        (small, large)
    else {
        return Err("expected both scripts to complete".into());
    };
    assert!(
        s_large > s_small * 5,
        "large string operations must cost significantly more byte-weighted steps: small={s_small}, large={s_large}"
    );
    // Tight byte-weighted step budget stops the large-string loop while allowing the small one.
    let tight = Bounds {
        max_steps: s_small + 20,
        ..Bounds::default()
    };
    let blocked = eval_script(
        "s = 'a' * 4096\nfor i in range(10):\n    s = s + ('b' * 4096)\nlen(s)",
        tight,
        stub_none,
    );
    assert!(
        matches!(blocked, EvalOutcome::Stopped { ref reason, .. } if reason.contains("step limit")),
        "expected step limit stop, got {blocked:?}"
    );
    Ok(())
}

#[test]
fn tick_count_limit_stops_tight_comprehensions() {
    let tight = Bounds {
        max_ticks: 500,
        ..Bounds::default()
    };
    let out = eval_script("[i for i in range(100000)]", tight, stub_none);
    assert!(
        matches!(out, EvalOutcome::Stopped { .. }),
        "expected tick limit stop, got {out:?}"
    );
}

#[test]
fn integer_cap_rejects_huge_literals_and_runtime_bigint_overflow() {
    // Huge literal (> i64::MAX) rejected before execution with line number.
    let lit = eval_script(
        "x = 1\ny = 99999999999999999999999999999999\ny",
        Bounds::default(),
        stub_none,
    );
    assert!(
        matches!(lit, EvalOutcome::Error { line: 2, ref message, .. } if message.contains("64-bit cap")),
        "expected line-2 64-bit literal error, got {lit:?}"
    );
    // Runtime BigInt via left shift rejected.
    let shift = eval_script("x = 1 << 200\nx", Bounds::default(), stub_none);
    assert!(
        matches!(shift, EvalOutcome::Error { ref message, .. } if message.contains("64-bit cap")),
        "expected runtime 64-bit shift cap error, got {shift:?}"
    );
    // Runtime BigInt via repeated multiplication rejected.
    let mul = eval_script(
        "x = 1000000000\nx = x * x * x\nx",
        Bounds::default(),
        stub_none,
    );
    assert!(
        matches!(mul, EvalOutcome::Error { ref message, .. } if message.contains("64-bit cap")),
        "expected runtime 64-bit multiply cap error, got {mul:?}"
    );
    // Values within i64 pass.
    let ok = eval_script("1 << 60", Bounds::default(), stub_none);
    assert!(
        matches!(ok, EvalOutcome::Done { ref result, .. } if result == &json!(1_i64 << 60)),
        "expected valid 64-bit int, got {ok:?}"
    );
}

#[test]
fn value_cap_and_total_look_bytes_cap_are_enforced() {
    // Final return value exceeding max_return_bytes is rejected.
    let small_ret = Bounds {
        max_return_bytes: 128,
        ..Bounds::default()
    };
    let big_ret = eval_script("'x' * 500", small_ret, stub_none);
    assert!(
        matches!(big_ret, EvalOutcome::Error { ref message, .. } if message.contains("byte cap")),
        "expected return byte cap error, got {big_ret:?}"
    );
    // Total look bytes cap (RFC: 4 MiB default; tested with 1 KiB cap).
    let small_total = Bounds {
        max_total_look_bytes: 1024,
        ..Bounds::default()
    };
    let out = eval_script(
        "acc = 0\nfor i in range(5):\n    acc += len(read('f.txt'))\nacc",
        small_total,
        |_req| LookResponse::Ok {
            value: json!("a".repeat(400)),
            bytes: 400,
        },
    );
    assert!(
        matches!(out, EvalOutcome::Stopped { looks: 3, ref reason } if reason.contains("total look-answer limit")),
        "expected total look bytes stop at look 3, got {out:?}"
    );
}

#[test]
fn look_count_cap_stops_script_cleanly() {
    let bounds = Bounds {
        max_looks: 3,
        ..Bounds::default()
    };
    let out = eval_script(
        "for i in range(10):\n    read('a.rs')\n'done'",
        bounds,
        |_| LookResponse::Ok {
            value: json!("hi"),
            bytes: 2,
        },
    );
    assert!(
        matches!(out, EvalOutcome::Stopped { looks: 3, ref reason } if reason.contains("exceeded limit of 3 looks")),
        "expected look limit stop at 3, got {out:?}"
    );
}

#[test]
fn dict_iteration_and_formatted_output_preserve_insertion_order() -> Result<(), String> {
    let out = eval_script(
        "d = {'z': 1, 'a': 2, 'm': 3}\n{'keys': list(d.keys()), 'd': d}",
        Bounds::default(),
        stub_none,
    );
    let EvalOutcome::Done {
        result_text,
        result,
        ..
    } = out
    else {
        return Err(format!("expected done, got {out:?}"));
    };
    assert_eq!(result["keys"], json!(["z", "a", "m"]));
    let pos_z = result_text.find("\"z\"").unwrap_or(usize::MAX);
    let pos_a = result_text.find("\"a\"").unwrap_or(usize::MAX);
    let pos_m = result_text.find("\"m\"").unwrap_or(usize::MAX);
    assert!(
        pos_z < pos_a && pos_a < pos_m,
        "formatted dict must preserve insertion order: {result_text}"
    );
    Ok(())
}

#[test]
fn hermetic_no_clock_no_random_no_io_no_try_no_pointer_address() -> Result<(), String> {
    // No clock, random, os, open, eval, exec, import, load.
    for expr in [
        "time()",
        "random()",
        "open('/etc/passwd')",
        "eval('1+1')",
        "exec('x=1')",
        "import os",
        "load('a.bzl', 'x')",
        "while True:\n    break",
        "try:\n    edit('a.rs')\nexcept:\n    pass",
    ] {
        let out = eval_script(expr, Bounds::default(), stub_none);
        assert!(
            matches!(out, EvalOutcome::Error { .. }),
            "expression `{expr}` must be rejected, got {out:?}"
        );
    }
    // No memory address in any printed/repr value.
    let reprs = eval_script(
        "def f(x):\n    return x\n[repr(f), repr(read), repr({'b': 1, 'a': 2}), str([1, 2, 3])]",
        Bounds::default(),
        stub_none,
    );
    let EvalOutcome::Done { result_text, .. } = reprs else {
        return Err(format!("expected repr list to evaluate, got {reprs:?}"));
    };
    assert!(
        !has_pointer_address(&result_text),
        "printed repr leaked a pointer address: {result_text}"
    );
    Ok(())
}

#[test]
fn heap_memory_cap_stops_allocation_bomb() {
    let bounds = Bounds {
        max_heap_bytes: 256 * 1024,
        ..Bounds::default()
    };
    let out = eval_script(
        "xs = []\nfor i in range(5000):\n    xs.append('a' * 1024)\nlen(xs)",
        bounds,
        stub_none,
    );
    assert!(
        matches!(out, EvalOutcome::Stopped { .. }),
        "expected heap memory stop, got {out:?}"
    );
}

#[test]
fn worker_subprocess_runs_confined_and_enforces_bounds() -> Result<(), String> {
    use crate::compose::worker::{WorkerMsg, WorkerProcess};
    let mut proc = WorkerProcess::spawn("{'k': 2 + 2}", Bounds::default())?;
    if writfold_runtime::contain::available() {
        assert!(
            proc.is_confined(),
            "worker must run inside empty bubblewrap sandbox when bwrap is available"
        );
    }
    let msg = proc.next_msg();
    assert!(
        matches!(msg, WorkerMsg::Done { looks: 0, ref result, .. } if result == &json!({"k": 4})),
        "expected worker Done with {{\"k\": 4}}, got {msg:?}"
    );
    Ok(())
}
