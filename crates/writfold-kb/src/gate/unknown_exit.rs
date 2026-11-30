//! `unknown_exit` (#238, RFC 2026-11-29-unresolved-is-not-no): the exit
//! statuses of a gate's command that mean the check did not run (a
//! wrapper's 127 for a missing checker, a shell's 126 and 127). One to
//! eight statuses from 1 to 255, each once; `0` is refused, since a pass
//! is never withheld by name. The list is the definition's; the decision
//! is the proved `writfold_core::gate::answered` and `gate::outcome`.
//! Reading is tested.
use crate::defs::{Check, Field};

/// The most statuses one gate may list.
const MOST: usize = 8;

/// Read `unknown_exit` for a gate of `class`; `Some(empty)` when absent.
pub fn check(c: &mut Check<'_>, class: &str) -> Option<Vec<i32>> {
    let takes = matches!(class, "mechanical" | "observed");
    let list = match c.ints("unknown_exit") {
        Field::Absent => return Some(Vec::new()),
        Field::Bad => return None,
        Field::Got(_) if !takes => {
            let why = format!("`unknown_exit` is not used by a {class} gate");
            c.not_here("unknown_exit", why, "only a gate with argv runs a command");
            return None;
        }
        Field::Got(l) => l,
    };
    let mut ok = true;
    if list.value.is_empty() || list.value.len() > MOST {
        let why = format!("`unknown_exit` lists one to {MOST} exit statuses");
        c.error("key.range", Some(list.span), why).label("here");
        ok = false;
    }
    let mut out: Vec<i32> = Vec::new();
    for item in &list.value {
        let code = i32::try_from(item.value)
            .ok()
            .filter(|n| (1..=255).contains(n));
        match code {
            None => {
                let why = match item.value {
                    0 => {
                        "exit status 0 is a pass and cannot be listed in `unknown_exit`".to_owned()
                    }
                    n => format!("{n} is not an exit status from 1 to 255"),
                };
                c.error("value.form", Some(item.span), why)
                    .label("not listed");
                ok = false;
            }
            Some(n) if out.contains(&n) => {
                let why = format!("`unknown_exit` lists {n} twice");
                c.error("value.twice", Some(item.span), why)
                    .label("listed again");
                ok = false;
            }
            Some(n) => out.push(n),
        }
    }
    ok.then_some(out)
}

/// The canonical line, only when written.
pub fn canonical(list: &[i32]) -> String {
    match list.is_empty() {
        true => String::new(),
        false => format!(
            "unknown_exit={}\n",
            serde_json::to_string(list).unwrap_or_default()
        ),
    }
}

#[cfg(test)]
mod tests {
    use crate::defs::Check;

    fn read(text: &str, class: &str) -> Result<Vec<i32>, String> {
        let mut c = Check::read("f.toml", text, "a gate definition");
        let got = super::check(&mut c, class);
        c.finish(got).map_err(|r| crate::defs::why(&r))
    }

    #[test]
    fn statuses_are_checked() {
        assert_eq!(read("", "mechanical"), Ok(Vec::new()));
        assert_eq!(
            read("unknown_exit = [126, 127]\n", "mechanical"),
            Ok(vec![126, 127])
        );
        for bad in [
            "[0]",
            "[256]",
            "[127, 127]",
            "[]",
            "[1, 2, 3, 4, 5, 6, 7, 8, 9]",
            "127",
            "[\"127\"]",
        ] {
            assert!(
                read(&format!("unknown_exit = {bad}\n"), "mechanical").is_err(),
                "{bad}"
            );
        }
        assert!(read("unknown_exit = [127]\n", "attested").is_err());
        assert_eq!(super::canonical(&[127]), "unknown_exit=[127]\n");
        assert_eq!(super::canonical(&[]), "");
    }
}
