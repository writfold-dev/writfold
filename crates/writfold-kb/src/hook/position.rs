//! The session-start "plan position": the current run's current step and
//! what it still owes, cut down from `plan status` (the verb's own rows,
//! so the hook says nothing `plan status` would not).
//!
//! Kept: the `[current]` step with its `read:` and `next:` lines, and each
//! done step shown `!stale` with its `why:` line. Dropped: the later steps,
//! the `done:` lines and notes. Without a visible current step, show the
//! plan's summary row or, if paged out, the trailer's summary word. A run
//! without a plan contributes nothing.

/// One answer row: its first line and its indented lines.
fn rows(text: &str) -> Vec<Vec<&str>> {
    let mut out: Vec<Vec<&str>> = Vec::new();
    for line in text.lines() {
        if line.starts_with("  ") {
            if let Some(row) = out.last_mut() {
                row.push(line);
            }
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            out.push(vec![line]);
        }
    }
    out
}

/// Only the final trailer describes the whole plan, even when no row fits.
fn trailer_field<'a>(status: &'a str, prefix: &str) -> Option<&'a str> {
    status
        .lines()
        .next_back()?
        .strip_prefix("# coverage=")?
        .split_whitespace()
        .find_map(|word| word.strip_prefix(prefix))
        .filter(|value| !value.is_empty())
}

/// The position block from a `plan status` answer; `None` without a plan.
/// `header` opens the block (it names where the lines came from).
pub fn block(status: &str, run: &str, header: &str) -> Option<String> {
    let steps: Vec<Vec<&str>> = rows(status)
        .into_iter()
        .filter(|r| r[0].starts_with("step "))
        .collect();
    let Some(i) = steps.iter().position(|r| r[0].contains(" [current] ")) else {
        let line = summary(status)?;
        return Some(format!("\n{header} for run {run}: {line}\n"));
    };
    let total = trailer_field(status, "steps=")?;
    let mut text = format!("\n{header} for run {run}: step {}/{total}\n", i + 1);
    let wanted = |row: &&Vec<&str>| row[0].contains(" [current] ") || row[0].ends_with(" !stale");
    for row in steps.iter().filter(wanted) {
        text.push_str(row[0]);
        text.push('\n');
        for more in &row[1..] {
            if !more.trim_start().starts_with("done:") {
                text.push_str(more);
                text.push('\n');
            }
        }
    }
    Some(text)
}

/// Closed steps alone do not establish completion: required work can be missing.
fn summary(status: &str) -> Option<String> {
    if let Some(line) = status.lines().find(|line| line.starts_with("plan ")) {
        return Some(
            line.rsplit_once(" @")
                .map_or(line, |(head, _)| head)
                .to_owned(),
        );
    }
    let word = trailer_field(status, "summary=")?;
    Some(format!("plan {word}"))
}

#[cfg(test)]
mod tests {
    use super::block;

    const STATUS: &str = "step c#1/research [done] backfilled [satisfied] @a:1\n  done: recorded x\n\
step c#1/implement [done] unit [stale] @b:1 !stale\n  why: no longer holds: unit [stale]\n  done: recorded y\n\
step c#1/review [current] owes: review [open] @c:1\n  next: writfold kb gate attest review --statement TEXT --by WHO\n\
step c#1/reflect [later] gates: reflected @c:1\n# note: plan c\n# coverage=partial steps=5 summary=incomplete\n";

    #[test]
    fn current_and_stale_steps_only() {
        let found = block(STATUS, "run-1", "Plan position").unwrap_or_default();
        assert_eq!(
            found,
            "\nPlan position for run run-1: step 3/5\n\
step c#1/implement [done] unit [stale] @b:1 !stale\n  why: no longer holds: unit [stale]\n\
step c#1/review [current] owes: review [open] @c:1\n  next: writfold kb gate attest review --statement TEXT --by WHO\n"
        );
    }

    #[test]
    fn a_closed_plan_says_how_it_ended() {
        let done = "step c#1/a [skipped] no time @a:1\nplan complete-with-exceptions 1 step: 0 passed, 0 attested, 0 waived, 1 skipped; policy=same @runs/r/plan/\n# trailer\n";
        assert_eq!(
            block(done, "run-1", "Plan").as_deref(),
            Some(
                "\nPlan for run run-1: plan complete-with-exceptions 1 step: 0 passed, 0 attested, 0 waived, 1 skipped; policy=same\n"
            )
        );
    }

    #[test]
    fn summary_survives_a_page_with_no_visible_current_step() {
        let page =
            "step c#1/a [done] no gates @a:1\n# coverage=partial steps=2 summary=incomplete\n";
        assert_eq!(
            block(page, "run-1", "Plan").as_deref(),
            Some("\nPlan for run run-1: plan incomplete\n")
        );
        let empty = "# coverage=partial shown=0 steps=1 summary=complete-stale needs=700\n";
        assert_eq!(
            block(empty, "run-1", "Plan").as_deref(),
            Some("\nPlan for run run-1: plan complete-stale\n")
        );
    }

    #[test]
    fn no_summary_is_not_completion() {
        let done =
            "step c#1/a [done] no gates @a:1\n# note: summary=complete\n# coverage=partial\n";
        assert_eq!(block(done, "run-1", "Plan"), None);
        assert_eq!(
            block(
                "# note: run run-1 has no plan\n# trailer\n",
                "run-1",
                "Plan"
            ),
            None
        );
    }
}
