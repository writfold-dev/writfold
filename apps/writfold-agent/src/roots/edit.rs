//! Allowing and disallowing a child's model in the operator's own harness
//! file (#1010). Only `[model] children` changes: every other line, comment
//! and the order stay byte for byte. An added model is a line of its own at
//! the start of the list, so no other line needs a comma, and taking it out
//! again restores the file.
use std::ops::Range;

/// The list's bytes in a file: its `[`, its `]` and each model's `{…}`.
struct List {
    open: usize,
    close: usize,
    items: Vec<Range<usize>>,
}

/// Each line with the byte it starts at.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive('\n').scan(0_usize, |at, line| {
        let start = *at;
        *at = at.saturating_add(line.len());
        Some((start, line))
    })
}

/// The end of the last `[model]` line, and the byte of the last list's `[`.
fn places(text: &str) -> (Option<usize>, Option<usize>) {
    let (mut inside, mut header, mut open) = (false, None, None);
    for (at, line) in lines(text) {
        let said = line.trim();
        if said.starts_with('[') && said.ends_with(']') && !said.contains('=') {
            inside = said == "[model]";
            if inside {
                header = Some(at.saturating_add(line.len()));
            }
            continue;
        }
        let Some((key, _)) = line.split_once('=') else {
            continue;
        };
        if inside && key.trim() == "children" {
            open = line.find('[').map(|found| at.saturating_add(found));
        }
    }
    (header, open)
}

/// The list that opens at `open`: strings and comments hide their brackets.
fn scan(text: &str, open: usize) -> Option<List> {
    let (mut depth, mut string, mut comment, mut began) = (0_usize, false, false, 0);
    let mut items = Vec::new();
    for (at, letter) in text.get(open..)?.char_indices() {
        let at = open.saturating_add(at);
        match letter {
            '\n' => comment = false,
            _ if comment => {}
            '"' => string = !string,
            _ if string => {}
            '#' => comment = true,
            '{' => {
                began = at;
                depth = depth.saturating_add(1);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                items.push(began..at.saturating_add(1));
            }
            '[' => depth = depth.saturating_add(1),
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(List {
                        open,
                        close: at,
                        items,
                    });
                }
            }
            _ => {}
        }
    }
    None
}

/// The line break this file uses.
fn newline(text: &str) -> &'static str {
    match text.contains("\r\n") {
        true => "\r\n",
        false => "\n",
    }
}

fn spliced(text: &str, at: Range<usize>, with: &str) -> String {
    let mut out = text.to_owned();
    out.replace_range(at, with);
    out
}

/// `text` with `id` in the list, and the list made where there is none.
fn added(text: &str, id: &str) -> Result<String, String> {
    let (item, end) = (format!("{{ id = \"{id}\" }}"), newline(text));
    let (_, open) = places(text);
    if let Some(open) = open {
        let list = scan(text, open).ok_or("the list is not closed")?;
        let first = list.open.saturating_add(1);
        let rest = text.get(first..).unwrap_or_default();
        // Nothing but a comment may follow `[` on its line: the list is
        // written over several lines, and the model gets one of them.
        let (line, _) = rest.split_once('\n').unwrap_or((rest, ""));
        let many = line.trim().is_empty() || line.trim().starts_with('#');
        if many {
            let after = first.saturating_add(line.len()).saturating_add(1);
            return Ok(spliced(text, after..after, &format!("  {item},{end}")));
        }
        let comma = match first == list.close {
            true => "",
            false => ", ",
        };
        return Ok(spliced(text, first..first, &format!("{item}{comma}")));
    }
    let block = format!("children = [{end}  {item},{end}]{end}");
    let mut out = text.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(end);
    }
    let (header, _) = places(&out);
    let Some(header) = header else {
        out.push_str(&format!("[model]{end}{block}"));
        return Ok(out);
    };
    Ok(spliced(&out, header..header, &block))
}

/// `text` with the model at `item` gone: its whole line when it stands on
/// one with nothing else, and only its own bytes when a comment or another
/// model shares the line.
fn removed(text: &str, item: Range<usize>) -> String {
    let start = text.get(..item.start).and_then(|s| s.rfind('\n'));
    let start = start.map_or(0, |at| at.saturating_add(1));
    let rest = text.get(item.end..).unwrap_or_default();
    let comma = rest
        .len()
        .saturating_sub(rest.trim_start_matches([' ', '\t']).len());
    let comma = match rest.get(comma..).and_then(|s| s.strip_prefix(',')) {
        // The one space an added model's comma has, and no more.
        Some(after) => comma.saturating_add(1 + usize::from(after.starts_with(' '))),
        None => 0,
    };
    let end = item.end.saturating_add(comma);
    let before = text.get(start..item.start).unwrap_or_default();
    let after = text.get(end..).unwrap_or_default();
    let (tail, _) = after.split_once('\n').unwrap_or((after, ""));
    if before.trim().is_empty() && tail.trim().is_empty() {
        let line = tail.len().saturating_add(1).min(after.len());
        return spliced(text, start..end.saturating_add(line), "");
    }
    spliced(text, item.start..end, "")
}

/// `text` with `id` allowed for children, or not. A file the reader does not
/// understand is not touched, and what comes out is read back before it is
/// given.
pub fn allow(text: &str, id: &str, on: bool) -> Result<String, String> {
    // A file may write the name bare or in full: both are the one model.
    let same = |one: &str| crate::providers::full(one) == crate::providers::full(id);
    let held = |text: &str| -> Result<bool, String> {
        let said = super::parse(text)?;
        Ok((said.children.iter().flatten()).any(|one| same(&one.id)))
    };
    if held(text)? == on {
        return Ok(text.to_owned());
    }
    if id.is_empty()
        || id.contains(|c: char| c.is_whitespace() || c.is_control() || "\"\\#".contains(c))
    {
        return Err(format!("{id:?} cannot be written in the file"));
    }
    let out = match on {
        true => added(text, id)?,
        false => {
            let (_, open) = places(text);
            let list = open.and_then(|open| scan(text, open));
            let list = list.ok_or("the list was not found")?;
            let named = |item: &Range<usize>| {
                let item = text.get(item.clone()).unwrap_or_default();
                super::children::read(&format!("[{}]", item.replace('\n', " ")))
                    .is_ok_and(|rows| rows.iter().any(|one| same(&one.id)))
            };
            let item = list.items.into_iter().find(named);
            removed(text, item.ok_or("the model was not found in the list")?)
        }
    };
    match held(&out)? == on {
        true => Ok(out),
        false => Err("the change did not take: edit the file by hand".to_owned()),
    }
}

/// `text` with open kept in Shift+Tab: `[mode] open_in_cycle = true`. Read
/// back before it is given, as [`allow`]'s is.
pub fn keep_open(text: &str) -> Result<String, String> {
    let held = |text: &str| -> Result<bool, String> {
        Ok(super::parse(text)?
            .mode
            .open_in_cycle
            .is_some_and(|(on, _)| on))
    };
    if held(text)? {
        return Ok(text.to_owned());
    }
    const LINE: &str = "open_in_cycle = true\n";
    let (mut inside, mut header, mut said) = (false, None, None);
    for (at, line) in lines(text) {
        let word = line.trim();
        if word.starts_with('[') && word.ends_with(']') && !word.contains('=') {
            inside = word == "[mode]";
            if inside {
                header = Some(at.saturating_add(line.len()));
            }
        } else if inside
            && (line.split_once('=')).is_some_and(|(key, _)| key.trim() == "open_in_cycle")
        {
            said = Some(at..at.saturating_add(line.len()));
        }
    }
    let mut out = text.to_owned();
    match (said, header) {
        (Some(line), _) => out.replace_range(line, LINE),
        (None, Some(end)) => {
            if !out.get(..end).is_some_and(|head| head.ends_with('\n')) {
                out.insert(end, '\n');
                out.insert_str(end.saturating_add(1), LINE);
            } else {
                out.insert_str(end, LINE);
            }
        }
        (None, None) => {
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("\n[mode]\n");
            out.push_str(LINE);
        }
    }
    match held(&out)? {
        true => Ok(out),
        false => Err("the change did not take: edit the file by hand".to_owned()),
    }
}

#[cfg(test)]
mod tests;
