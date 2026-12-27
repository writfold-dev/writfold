//! The tokens of a printed page, for the tests' reader: names (bare or in
//! backticks), texts, whole numbers and symbols. Comments are dropped.

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Token {
    /// A bare word.
    Word(String),
    /// A name in backticks: never a word of the language.
    Quoted(String),
    Text(String),
    Int(i64),
    Sym(&'static str),
}

const SYMS: [&str; 10] = ["->", "..", "{", "}", "(", ")", ":", ",", "|", "?"];

fn escape(chars: &mut std::str::Chars<'_>) -> Result<char, String> {
    match chars.next() {
        Some('\\') => Ok('\\'),
        Some('"') => Ok('"'),
        Some('n') => Ok('\n'),
        Some('t') => Ok('\t'),
        Some('u') => {
            let hex: String = chars
                .skip_while(|c| *c == '{')
                .take_while(|c| *c != '}')
                .collect();
            let code = u32::from_str_radix(&hex, 16).map_err(|e| e.to_string())?;
            char::from_u32(code).ok_or_else(|| format!("no character {hex}"))
        }
        other => Err(format!("the escape {other:?}")),
    }
}

/// A text from just after its quote; what is left after the closing one.
fn text(rest: &str) -> Result<(String, &str), String> {
    let mut chars = rest.chars();
    let mut out = String::new();
    loop {
        match chars.next() {
            Some('"') => return Ok((out, chars.as_str())),
            Some('\\') => out.push(escape(&mut chars)?),
            Some(c) if c.is_control() => return Err("a raw control character".into()),
            Some(c) => out.push(c),
            None => return Err("a text does not end".into()),
        }
    }
}

/// The bytes of a bare name at the start of `rest`: a `-` only between
/// two parts of a word.
fn word(rest: &str) -> usize {
    let b = rest.as_bytes();
    let part = |i: usize| {
        b.get(i)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
    };
    let mut n = 0;
    while part(n) || (matches!(b.get(n), Some(b'-' | b'/')) && part(n + 1)) {
        n += 1;
    }
    n
}

pub fn tokens(page: &str) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut rest = page;
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() {
            rest = &rest[first.len_utf8()..];
        } else if rest.starts_with("--") {
            rest = rest.find('\n').map_or("", |at| &rest[at..]);
        } else if let Some(after) = rest.strip_prefix('"') {
            let (value, left) = text(after)?;
            out.push(Token::Text(value));
            rest = left;
        } else if let Some(after) = rest.strip_prefix('`') {
            let (name, left) = after.split_once('`').ok_or("a backtick does not end")?;
            out.push(Token::Quoted(name.to_owned()));
            rest = left;
        } else if let Some(sym) = SYMS.iter().find(|s| rest.starts_with(**s)) {
            out.push(Token::Sym(sym));
            rest = &rest[sym.len()..];
        } else {
            let sign = usize::from(first == '-');
            let n = word(&rest[sign..]) + sign;
            let (taken, left) = rest.split_at(n);
            out.push(match taken.parse::<i64>() {
                Ok(number) => Token::Int(number),
                Err(_) if n > sign && sign == 0 => Token::Word(taken.to_owned()),
                Err(_) => return Err(format!("no token starts {rest:.20?}")),
            });
            rest = left;
        }
    }
    Ok(out)
}
