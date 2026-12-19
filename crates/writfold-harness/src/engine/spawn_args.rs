//! What a spawn call asks for besides its task (#526): `args` is the task
//! text, or a JSON object with `task`, `tree` (`"own"` or `"shared"`) and
//! `write` (a boolean). Anything else is the task as written.

/// A spawn's task and what it asks for.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Options {
    pub task: String,
    /// It asks to write.
    pub write: bool,
    /// It asks for a tree of its own.
    pub own: bool,
}

/// The options in `args`. A tree of its own implies write unless `write`
/// says otherwise.
pub(crate) fn options(args: &str) -> Options {
    let plain = || Options {
        task: args.to_owned(),
        write: false,
        own: false,
    };
    let trimmed = args.trim();
    let Some(body) = trimmed
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return plain();
    };
    let mut task = None;
    let mut tree = None;
    let mut write = None;
    let mut chars = body.chars().peekable();
    loop {
        skip(&mut chars, |c| c.is_whitespace() || c == ',');
        if chars.peek().is_none() {
            break;
        }
        let Some(key) = string(&mut chars) else {
            return plain();
        };
        skip(&mut chars, char::is_whitespace);
        if chars.next() != Some(':') {
            return plain();
        }
        skip(&mut chars, char::is_whitespace);
        if chars.peek() == Some(&'"') {
            let Some(text) = string(&mut chars) else {
                return plain();
            };
            match key.as_str() {
                "task" => task = Some(text),
                "tree" => tree = Some(text),
                _ => {}
            }
        } else {
            let word: String =
                std::iter::from_fn(|| chars.next_if(|c| c.is_alphanumeric())).collect();
            match (key.as_str(), word.as_str()) {
                ("write", "true") => write = Some(true),
                ("write", "false") => write = Some(false),
                (_, "true" | "false" | "null") => {}
                _ => return plain(),
            }
        }
    }
    let own = tree.as_deref() == Some("own");
    Options {
        task: task.unwrap_or_default(),
        write: write.unwrap_or(own),
        own,
    }
}

fn skip(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, skipped: impl Fn(char) -> bool) {
    while chars.next_if(|c| skipped(*c)).is_some() {}
}

/// One JSON string, unescaped; none if it is not closed or not a string.
fn string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    if chars.next()? != '"' {
        return None;
    }
    let mut text = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(text),
            '\\' => match chars.next()? {
                'n' => text.push('\n'),
                't' => text.push('\t'),
                'r' => text.push('\r'),
                'u' => {
                    let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                    text.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                other => text.push(other),
            },
            other => text.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_the_task_and_asks_for_nothing() {
        let got = options("review the diff");
        assert_eq!(
            got,
            Options {
                task: "review the diff".into(),
                write: false,
                own: false
            }
        );
    }

    #[test]
    fn a_json_object_names_the_task_and_what_it_asks_for() {
        let got = options(r#"{"task": "fix \"a\"\nthen b", "tree": "own"}"#);
        assert_eq!(got.task, "fix \"a\"\nthen b");
        assert!(got.own && got.write);
        let got = options(r#"{"task":"x","write":true}"#);
        assert!(got.write && !got.own);
        let got = options(r#"{"task":"x","tree":"own","write":false}"#);
        assert!(got.own && !got.write);
    }

    #[test]
    fn a_broken_object_is_the_task_as_written() {
        for args in [r#"{"task": "x"#, "{task: x}", r#"{"task" "x"}"#] {
            assert_eq!(options(args).task, args);
        }
    }
}
