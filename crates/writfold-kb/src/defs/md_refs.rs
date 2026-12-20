//! The reader of references in instruction text (RFC
//! 2026-12-19-instruction-references): a code span whose whole content is
//! one of the closed forms (`skill:<id>`, `agent:<id>`, `gate:<id>`,
//! `deliver:<id>`, `flow:<flow>[.<row>]`, `path:<path>`), and a Markdown
//! link, inline or by reference definition, with a relative target.
//! Fenced and indented code blocks are not read. Writfold's own and small:
//! no Markdown library, since the forms are closed. Tested, with a corpus.

/// Which form a reference is written in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Form {
    Skill,
    Agent,
    Gate,
    Deliver,
    Flow,
    /// `path:<path>`: from the root that holds the definition.
    Path,
    /// A link target: from the directory of the instruction file.
    Link,
}

impl Form {
    /// The word written before the colon.
    pub fn word(self) -> &'static str {
        match self {
            Form::Skill => "skill",
            Form::Agent => "agent",
            Form::Gate => "gate",
            Form::Deliver => "deliver",
            Form::Flow => "flow",
            Form::Path => "path",
            Form::Link => "link",
        }
    }
}

/// One reference: what it names and the bytes that write it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Found {
    pub form: Form,
    /// The id, the pattern or the path (a link's, without `#` and `?`).
    pub target: String,
    pub start: usize,
    pub end: usize,
}

fn id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
}

/// The reference a code span's content is, if it is one.
fn span_form(content: &str) -> Option<(Form, String, usize)> {
    let lead = content.len() - content.trim_start().len();
    let content = content.trim();
    let (word, rest) = content.split_once(':')?;
    let form = match word {
        "skill" => Form::Skill,
        "agent" => Form::Agent,
        "gate" => Form::Gate,
        "deliver" => Form::Deliver,
        "flow" => Form::Flow,
        "path" => Form::Path,
        _ => return None,
    };
    let ok = match form {
        Form::Path => !rest.is_empty() && !rest.chars().any(char::is_whitespace),
        _ => !rest.is_empty() && rest.chars().all(id_char),
    };
    ok.then(|| (form, rest.to_owned(), lead + word.len() + 1))
}

/// Whether a link target is a relative path: no scheme, not `/` or `#`.
fn relative(target: &str) -> Option<String> {
    let target = target.trim();
    let head = target.split(['#', '?']).next().unwrap_or("");
    let scheme = target.split_once(':').is_some_and(|(s, _)| {
        !s.is_empty()
            && s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    (!head.is_empty() && !scheme && !target.starts_with(['/', '#', '<'])).then(|| head.to_owned())
}

/// The text with each line of a fenced or indented code block blanked
/// (bytes keep their offsets).
fn masked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<(char, usize)> = None;
    let (mut prev_blank, mut prev_code, mut in_list) = (true, false, false);
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let trimmed = body.trim_start();
        let indent = body.len() - trimmed.len();
        let run = |c: char| trimmed.chars().take_while(|x| *x == c).count();
        let code = match fence {
            Some((c, n)) => {
                if indent < 4 && run(c) >= n && trimmed.trim_start_matches(c).trim().is_empty() {
                    fence = None;
                }
                true
            }
            None => {
                let open = [('`', run('`')), ('~', run('~'))]
                    .into_iter()
                    .find(|(_, n)| *n >= 3 && indent < 4);
                match open {
                    Some(f) => {
                        fence = Some(f);
                        true
                    }
                    None => {
                        let tabbed = body.starts_with('\t') || indent >= 4;
                        tabbed && (prev_blank || prev_code) && !in_list
                    }
                }
            }
        };
        if !trimmed.is_empty() && indent < 4 && !code {
            in_list = trimmed.starts_with(['-', '*', '+'])
                || trimmed.split_once('.').is_some_and(|(n, r)| {
                    !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && r.starts_with(' ')
                });
        }
        match code {
            true => out.extend(line.chars().map(|c| if c == '\n' { '\n' } else { ' ' })),
            false => out.push_str(line),
        }
        prev_blank = trimmed.is_empty();
        prev_code = code && !prev_blank;
    }
    out
}

/// The end of a code span opened by `n` backticks at `from`, within the
/// paragraph: the start of the closing run.
fn close_of(text: &str, from: usize, n: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = from;
    while at < bytes.len() {
        if bytes[at] == b'\n' {
            let after = text.get(at + 1..).unwrap_or("");
            if after
                .trim_start_matches([' ', '\t', '\r'])
                .starts_with('\n')
            {
                return None;
            }
        }
        if bytes[at] == b'`' {
            let len = bytes[at..].iter().take_while(|b| **b == b'`').count();
            if len == n {
                return Some(at);
            }
            at += len;
        } else {
            at += 1;
        }
    }
    None
}

/// The `](target)` after a `]` at `at`, with the target's bytes.
fn inline_target(text: &str, at: usize) -> Option<(usize, usize)> {
    let rest = text.get(at..)?.strip_prefix("](")?;
    let start = at + 2;
    let end = rest.find(')')?;
    let inside = &rest[..end];
    let first = inside.trim_start();
    let skipped = inside.len() - first.len();
    let token = first.split(char::is_whitespace).next().unwrap_or("");
    Some((start + skipped, start + skipped + token.len()))
}

/// A reference definition line `[label]: target`.
fn definition(line: &str, base: usize) -> Option<(usize, usize)> {
    let indent = line.len() - line.trim_start().len();
    let rest = line.trim_start().strip_prefix('[')?;
    let (label, after) = rest.split_once("]:")?;
    if indent > 3 || label.is_empty() || label.contains(['[', ']']) {
        return None;
    }
    let target = after.trim_start();
    let token = target.split(char::is_whitespace).next().unwrap_or("");
    let start = base + line.len() - target.len();
    Some((start, start + token.len()))
}

/// Every reference in `text`, in order.
pub fn read(text: &str) -> Vec<Found> {
    let seen = masked(text);
    let mut out: Vec<Found> = Vec::new();
    let mut base = 0;
    for line in seen.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        if let Some((s, e)) = definition(body, base)
            && let Some(target) = relative(&seen[s..e])
        {
            out.push(Found {
                form: Form::Link,
                target,
                start: s,
                end: e,
            });
        }
        base += line.len();
    }
    spans_and_links(&seen, &mut out);
    out.sort_by_key(|f| f.start);
    out
}

fn spans_and_links(seen: &str, out: &mut Vec<Found>) {
    let bytes = seen.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'`' => {
                let n = bytes[at..].iter().take_while(|b| **b == b'`').count();
                let open = at + n;
                match close_of(seen, open, n) {
                    Some(close) => {
                        if let Some((form, target, off)) = span_form(&seen[open..close]) {
                            let start = open
                                + (seen[open..close].len() - seen[open..close].trim_start().len())
                                + off;
                            out.push(Found {
                                form,
                                target: target.clone(),
                                start,
                                end: start + target.len(),
                            });
                        }
                        at = close + n;
                    }
                    None => at = open,
                }
            }
            b']' => {
                if let Some((s, e)) = inline_target(seen, at)
                    && let Some(target) = relative(&seen[s..e])
                {
                    out.push(Found {
                        form: Form::Link,
                        target,
                        start: s,
                        end: e,
                    });
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
}
