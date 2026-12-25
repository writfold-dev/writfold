//! A name from the repository as a line holds it: quoted, on one row, and
//! everything that draws as nothing named, as where a command is asked about.
use writfold_harness_view::inert::{Rule, written};

/// `name` in quotes, its backslashes and quotes escaped.
pub(crate) fn quoted(name: &str) -> String {
    format!("\"{}\"", escaped(name))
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
