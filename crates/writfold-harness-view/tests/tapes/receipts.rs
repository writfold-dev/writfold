//! Every form of a receipt line (#908), and answers with markdown (#910).
use super::{MAIN, Step, did, output, prompt, start, text};
use writfold_harness::{did::Did, tool::Status};

/// What a receipt says of each way a call can go (#908).
fn receipts() -> Vec<Step> {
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

/// The block of a report draft (#889; `docs/design/commands.md#reportcall`).
fn reported() -> Vec<Step> {
    let rows = "A second call returns fewer rows than its receipt says\ndraft 3fa9c1d2e4b07a55 \u{b7} seen 2 times \u{b7} replaced: 2 paths, your home folder";
    let trailer = "# coverage=complete source=report:3fa9c1d2e4b07a55 record=ledger:s-1#41";
    vec![
        prompt("count the unwraps"),
        start(MAIN, 41, "report", "search \u{b7} bug"),
        output(41, rows),
        did(41, Status::Ok, trailer, &[]),
        text(
            MAIN,
            "I noted the mismatch as a draft report. I will count the rows myself and go on.",
        ),
    ]
}

/// The host's block for a draft it made itself (#891).
fn host_report() -> Vec<Step> {
    vec![
        prompt("go on"),
        super::v(writfold_harness::event::View::Injected {
            agent: MAIN,
            source: "report:drafted 3fa9c1d2e4b07a55".into(),
            text: "by the host \u{b7} kept on this machine, not sent \u{b7} /reports".into(),
        }),
    ]
}

/// The answer of the markdown frames (`docs/design/commands.md`).
const MARKDOWN: &str = include_str!("answer.md");

/// An answer that has not ended: a fence, a mark and a table are open.
const OPEN: &str =
    "Run:\n\n```sh\nls -la\n```\n\n| File | What |\n|---|---|\n| `a.rs` | **the first";

pub fn answers() -> Vec<(&'static str, Vec<Step>)> {
    let ask = || prompt("what changed?");
    vec![
        ("receipts", receipts()),
        ("report_call", reported()),
        ("report_host", host_report()),
        (
            "markdown",
            vec![
                ask(),
                // The ASCII frames hold what the layout adds, so no emoji.
                text(MAIN, &MARKDOWN.replace(" \u{2705}", "")),
                prompt("thanks"),
            ],
        ),
        ("markdown_open", vec![ask(), text(MAIN, OPEN)]),
    ]
}
