//! `deliver --part NAME=FILE` (#188): the parts of a bundled candidate, as
//! typed arguments. Arguments only; the logic is in
//! `writfold_kb::deliver::parts`.
use super::args::Common;
use super::writes::get;
use std::path::PathBuf;

/// `--part NAME=FILE`, each in the order given (#188).
pub(super) fn named_files(common: &Common) -> Result<Vec<(String, PathBuf)>, String> {
    if !common.values.contains_key("part") {
        return Ok(Vec::new());
    }
    super::checkpoint::all(common, "part")
        .iter()
        .map(|p| match p.split_once('=') {
            Some((name, file)) if !name.is_empty() && !file.is_empty() => {
                Ok((name.to_owned(), PathBuf::from(file)))
            }
            _ => Err(format!("--part takes NAME=FILE, not {p:?}")),
        })
        .collect()
}

/// `--from FILE`, or, with `--part`, none (an empty path): a candidate is
/// one file or several named parts, not both.
pub(super) fn from_or_parts(common: &Common, sub: &str) -> Result<PathBuf, String> {
    match (get(common, "from"), common.values.contains_key("part")) {
        (Some(_), true) => Err(format!(
            "deliver {sub} takes --from or --part NAME=FILE, not both"
        )),
        (Some(from), false) => Ok(PathBuf::from(from)),
        (None, true) => Ok(PathBuf::new()),
        (None, false) => Err(format!("deliver {sub} needs --from or --part NAME=FILE")),
    }
}

#[cfg(test)]
mod tests {
    use writfold_kb::Verb;
    use writfold_kb::deliver::DeliverVerb;

    fn verb(args: &[&str]) -> Result<Verb, String> {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        super::super::args::verb_of(&args)
    }

    #[test]
    fn parts_name_a_bundle() -> Result<(), String> {
        let bundle = verb(&[
            "deliver",
            "prepare",
            "--mode",
            "pr",
            "--part",
            "title=t.txt",
            "--part",
            "body=b.md",
        ])?;
        assert!(matches!(
            bundle,
            Verb::Deliver(DeliverVerb::Prepare(ref p))
                if p.parts.len() == 2 && p.parts[0].0 == "title" && p.parts[1].0 == "body"
        ));
        assert!(matches!(
            verb(&["deliver", "match", "--part", "title=t.txt"])?,
            Verb::Deliver(DeliverVerb::Match { ref parts, .. }) if parts.len() == 1
        ));
        assert!(matches!(
            verb(&["deliver", "payload", "--part", "title"])?,
            Verb::Deliver(DeliverVerb::Payload { part: Some(ref p), .. }) if p == "title"
        ));
        for bad in [
            &[
                "deliver", "prepare", "--mode", "m", "--from", "f", "--part", "a=b",
            ][..],
            &["deliver", "prepare", "--mode", "m", "--part", "nofile"],
            &["deliver", "status", "--part", "a=b"],
        ] {
            assert!(verb(bad).is_err(), "{bad:?}");
        }
        for bad in [
            &[
                "deliver", "prepare", "--mode", "m", "--from", "f", "--part", "a=b",
            ][..],
            &["deliver", "prepare", "--mode", "m", "--part", "nofile"],
            &["deliver", "match", "--part", "=file"],
            &["deliver", "status", "--part", "a=b"],
        ] {
            assert!(verb(bad).is_err(), "{bad:?}");
        }
        Ok(())
    }
}
