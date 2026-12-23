//! `[tasks]` (#989): how many run, how long, and whether an end wakes the
//! model. The operator's file sets; a project's can only lower.
use writfold_core::native::task::waking;
use writfold_harness::standings::Tasks;

/// The longest life a file may give a task, in hours.
const MOST_HOURS: u64 = 24;

fn number(key: &str, value: &str) -> Result<u64, String> {
    value
        .parse()
        .map_err(|why| format!("`{key}` is a whole number: {why}"))
}

/// Apply one `key = value`. `own` is the operator's file.
pub(super) fn apply(
    tasks: &mut Tasks,
    (key, value): (&str, &str),
    own: bool,
) -> Result<(), String> {
    if key == "wake" {
        let said = value
            .parse()
            .map_err(|why| format!("`wake` is true or false: {why}"))?;
        tasks.wake = if own { said } else { waking(said, tasks.wake) };
        return Ok(());
    }
    let said = number(key, value)?;
    let lower = |held: u64| if own { said } else { said.min(held) };
    let count = |held: usize| {
        let held = u64::try_from(held).unwrap_or(u64::MAX);
        usize::try_from(lower(held)).map_err(|why| format!("`{key}` is too large: {why}"))
    };
    match key {
        "session" => tasks.session = count(tasks.session)?,
        "agent" => tasks.agent = count(tasks.agent)?,
        "wakes" => {
            let held = lower(u64::from(tasks.wakes));
            tasks.wakes = u32::try_from(held).map_err(|why| format!("`wakes`: {why}"))?;
        }
        _ => {
            if said == 0 || said > MOST_HOURS {
                return Err(format!("`hours` is 1 to {MOST_HOURS}"));
            }
            tasks.hours = lower(tasks.hours);
        }
    }
    Ok(())
}
