//! A name from the repository as a line holds it: quoted, on one row, and
//! everything that draws as nothing named, as where a command is asked about.
use writfold_harness_view::inert::{Rule, written};

/// The most characters of one name, which holds a whole path too.
const MOST: usize = 300;

/// `name` in quotes, its backslashes and quotes escaped, no longer than
/// [`MOST`].
pub(crate) fn quoted(name: &str) -> String {
    cut(name, MOST)
}

/// As [`quoted`], no longer than `most` characters.
pub(crate) fn cut(name: &str, most: usize) -> String {
    let named = escaped(name);
    let mut short: String = named.chars().take(most).collect();
    if short.len() < named.len() {
        short.push('…');
    }
    format!("\"{short}\"")
}

fn escaped(name: &str) -> String {
    let plain = name.replace('\\', "\\\\").replace('"', "\\\"");
    written(Rule::Whole, &plain)
}

/// The words of one verb line: split at blanks, except inside single or
/// double quotes, which are removed. No escapes and no expansion.
pub(crate) fn words(line: &str) -> Result<Vec<String>, String> {
    let (mut out, mut word, mut open, mut quote) = (Vec::new(), String::new(), false, None);
    for ch in line.chars() {
        match quote {
            Some(mark) if ch == mark => quote = None,
            Some(_) => word.push(ch),
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                open = true;
            }
            None if ch.is_whitespace() => {
                if open {
                    out.push(std::mem::take(&mut word));
                }
                open = false;
            }
            None => {
                word.push(ch);
                open = true;
            }
        }
    }
    if quote.is_some() {
        return Err("kb: a quote is left open; close it and send the line again".into());
    }
    if open {
        out.push(word);
    }
    Ok(out)
}

/// A word as a shell reads it back: as written where that is plain.
pub(crate) fn shell_word(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-./:=,@+".contains(c);
    match !word.is_empty() && word.chars().all(plain) {
        true => word.to_owned(),
        false => format!("'{}'", word.replace('\'', "'\\''")),
    }
}

#[cfg(test)]
mod tests {
    use super::{cut, quoted};

    #[test]
    fn a_name_cannot_end_its_quotes_or_its_line() {
        assert_eq!(quoted("a\"b\\c\td\ne"), r#""a\"b\\c\td\ne""#);
        assert_eq!(quoted("x\u{202e}y"), r#""x\u{202e}y""#);
        assert_eq!(cut("abcdef", 3), "\"abc…\"");
    }
}
