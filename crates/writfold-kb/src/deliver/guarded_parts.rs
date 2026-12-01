//! The guard's denial for a call under a route for a bundled candidate
//! (#188): it names each part that is not the candidate's. The decision
//! itself is [`writfold_core::delivery::parts::parts_match`] over each
//! part's standing, made in [`super::guarded`]; this words the refusal.
use super::found::Found;
use super::guarded::{Call, Read, held};

/// `part title differs from candidate X's`, `part body could not be read
/// (why)`, or `part diagram is not a part of candidate X (it has: …)`.
fn faults(f: &Found, named: &[(String, Read)]) -> Vec<String> {
    let mut out = Vec::new();
    for (name, read) in named {
        match (f.part(name), read) {
            (None, _) => out.push(format!(
                "part {name} is not a part of candidate {} (it has: {})",
                f.c.id,
                f.part_names().join(", ")
            )),
            (Some(_), Read::Unread(why)) => {
                out.push(format!("part {name} could not be read ({why})"));
            }
            (Some(have), Read::Bytes(given))
                if super::guarded::trimmed(have) != super::guarded::trimmed(given) =>
            {
                out.push(format!("part {name} differs from candidate {}'s", f.c.id));
            }
            _ => {}
        }
    }
    out
}

/// The reason a call that names `named` parts may not proceed.
pub fn refusal(run: &str, found: &[Found], call: &Call<'_>, named: &[(String, Read)]) -> String {
    let same = |f: &&Found| faults(f, named).is_empty() && !named.is_empty();
    if let Some(f) = found.iter().rev().find(same)
        && let Some(why) = held(f, call)
    {
        return why;
    }
    let mode = call.mode.unwrap_or("M");
    let of_mode = |f: &&Found| call.mode.is_none_or(|m| f.mode.as_deref() == Some(m));
    let live = found
        .iter()
        .rev()
        .filter(|f| f.withdrawn.is_none())
        .filter(of_mode);
    let nearest = live
        .clone()
        .find(|f| f.ready && f.posted.is_none())
        .or(live.clone().next());
    match nearest {
        Some(f) => {
            let faults = faults(f, named);
            let what = match faults.is_empty() {
                true => "these parts are not a candidate's".to_owned(),
                false => faults.join("; "),
            };
            format!(
                "{what}. The nearest {mode} candidate is {} ({}); post its parts as prepared (writfold kb deliver payload {} --part NAME), or prepare these: writfold kb deliver prepare --mode {mode} --part NAME=FILE",
                f.c.id,
                match f.ready {
                    true => "ready",
                    false => "not ready",
                },
                f.c.id
            )
        }
        None => format!(
            "no live {mode} candidate of run {run} holds the parts being posted; prepare and check one: writfold kb deliver prepare --mode {mode} --part NAME=FILE"
        ),
    }
}
