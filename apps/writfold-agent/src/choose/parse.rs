//! Argument parser for `writfold-agent choose` (#1155).
use writfold_harness_view::choose::{Does, MAX_DOES_PER_ROW, Row, Spec};

/// Parse arguments after `choose` into a validated [`Spec`].
pub(super) fn parse(args: &[String]) -> Result<Spec, String> {
    let mut title: Option<String> = None;
    let mut lead: Option<String> = None;
    let mut note: Option<String> = None;
    let mut rows: Vec<Row> = Vec::new();
    let mut does: Vec<(String, Does)> = Vec::new();
    let mut i = 0_usize;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--title" => {
                title = Some(take_one(args, &mut i, "--title")?);
            }
            "--lead" => {
                lead = Some(take_one(args, &mut i, "--lead")?);
            }
            "--note" => {
                note = Some(take_one(args, &mut i, "--note")?);
            }
            "--row" => {
                let (id, label, says) = take_three(args, &mut i, "--row")?;
                if id.is_empty() || id.contains(['\n', '\r']) {
                    return Err("--row ID must be non-empty without newlines".to_owned());
                }
                if label.is_empty() {
                    return Err("--row LABEL must be non-empty".to_owned());
                }
                if rows.iter().any(|r| r.id == id) {
                    return Err(format!("duplicate --row ID: {id}"));
                }
                rows.push(Row {
                    id,
                    label,
                    says,
                    does: Vec::new(),
                });
            }
            "--does" => {
                let (id, label, text) = take_three(args, &mut i, "--does")?;
                if label.is_empty() {
                    return Err("--does LABEL must be non-empty".to_owned());
                }
                does.push((id, Does { label, text }));
            }
            other => {
                return Err(format!("unknown option `{other}`"));
            }
        }
    }
    let title = title
        .filter(|s| !s.is_empty())
        .ok_or("--title is required")?;
    let lead = lead.filter(|s| !s.is_empty()).ok_or("--lead is required")?;
    if rows.is_empty() {
        return Err("at least one --row is required".to_owned());
    }
    for (id, item) in does {
        let Some(row) = rows.iter_mut().find(|r| r.id == id) else {
            return Err(format!("--does names unknown row ID `{id}`"));
        };
        if row.does.len() >= MAX_DOES_PER_ROW {
            return Err(format!(
                "row `{id}` has more than {MAX_DOES_PER_ROW} --does entries"
            ));
        }
        row.does.push(item);
    }
    Ok(Spec {
        title,
        lead,
        note,
        rows,
    })
}

fn take_one(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    let Some(val) = args.get(i.saturating_add(1)) else {
        return Err(format!("{flag} requires TEXT"));
    };
    *i = i.saturating_add(2);
    Ok(val.clone())
}

fn take_three(
    args: &[String],
    i: &mut usize,
    flag: &str,
) -> Result<(String, String, String), String> {
    let (Some(a), Some(b), Some(c)) = (
        args.get(i.saturating_add(1)),
        args.get(i.saturating_add(2)),
        args.get(i.saturating_add(3)),
    ) else {
        return Err(format!("{flag} requires 3 arguments"));
    };
    *i = i.saturating_add(4);
    Ok((a.clone(), b.clone(), c.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn parses_valid_choose_arguments_and_attaches_does() -> Result<(), String> {
        let spec = parse(&s(&[
            "--title",
            "Optional",
            "--lead",
            "Add anything else?",
            "--note",
            "None needed.",
            "--row",
            "plugin",
            "Claude Code plugin",
            "hooks and skills",
            "--row",
            "crawl",
            "The crawler",
            "fetches web pages",
            "--does",
            "plugin",
            "runs",
            "$ claude plugin install writfold@writfold",
        ]))?;
        assert_eq!(spec.rows.len(), 2);
        assert_eq!(spec.rows[0].does.len(), 1);
        assert!(spec.rows[1].does.is_empty());
        Ok(())
    }

    #[test]
    fn refuses_missing_rows_unknown_does_and_fourth_does() {
        assert!(parse(&s(&["--title", "T", "--lead", "L"])).is_err());
        assert!(
            parse(&s(&[
                "--title", "T", "--lead", "L", "--row", "a", "A", "s", "--does", "b", "runs", "x"
            ]))
            .is_err()
        );
        assert!(
            parse(&s(&[
                "--title", "T", "--lead", "L", "--row", "a", "A", "s", "--does", "a", "r", "1",
                "--does", "a", "r", "2", "--does", "a", "r", "3", "--does", "a", "r", "4",
            ]))
            .is_err()
        );
    }
}
