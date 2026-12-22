//! Every form of a receipt line (#908).
use super::{MAIN, Step, did, output, prompt, start};
use writfold_harness::{did::Did, tool::Status};

/// What a receipt says of each way a call can go (#908).
pub fn receipts() -> Vec<Step> {
    let mut steps = vec![prompt("each way")];
    for (at, tool, subject, row, status, acts) in [
        (
            20,
            "run",
            "python3 -m unittest",
            "FAILED (failures=3)",
            Status::Ok,
            &[Did::Exit(Some(1))][..],
        ),
        (
            21,
            "run",
            "sleep 400",
            "",
            Status::Error,
            &[Did::TimedOut { after_s: 120 }, Did::Unknown],
        ),
        (
            22,
            "run",
            "sleep 40; echo finished",
            "",
            Status::Error,
            &[Did::Stopped, Did::Unknown],
        ),
        (
            23,
            "run",
            "gh pr view 3",
            "open",
            Status::Ok,
            &[Did::Exit(Some(0)), Did::Unobserved],
        ),
        (
            24,
            "edit",
            "tests/test_income.py",
            "",
            Status::Ok,
            &[Did::Created { lines: 51 }],
        ),
        (25, "ask", "Which one?", "", Status::Ok, &[Did::Answered]),
    ] {
        steps.push(start(MAIN, at, tool, subject));
        if !row.is_empty() {
            steps.push(output(at, row));
        }
        let trailer = format!("# coverage=unknown source=none record=ledger:s-1#{at}");
        steps.push(did(at, status, &trailer, acts));
    }
    steps
}
