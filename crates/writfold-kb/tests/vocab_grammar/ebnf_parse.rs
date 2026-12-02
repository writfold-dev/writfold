//! Reading the `ebnf` blocks of the page into rules (#303).
use super::ebnf::E;

// ---- reading the blocks ----

struct Lexer<'a> {
    at: std::iter::Peekable<std::str::Chars<'a>>,
}

#[derive(Clone, Debug, PartialEq)]
enum T {
    Id(String),
    Str(String),
    Hex(char),
    Class(bool, Vec<(char, char)>),
    Sym(char),
}

fn hex(l: &mut Lexer<'_>) -> Result<char, String> {
    let mut digits = String::new();
    while let Some(c) = l.at.peek().copied().filter(char::is_ascii_hexdigit) {
        digits.push(c);
        l.at.next();
    }
    let n = u32::from_str_radix(&digits, 16).map_err(|e| format!("#x{digits}: {e}"))?;
    char::from_u32(n).ok_or_else(|| format!("#x{digits} is no character"))
}

fn atom(l: &mut Lexer<'_>) -> Result<char, String> {
    match l.at.next() {
        Some('#') if l.at.peek() == Some(&'x') => {
            l.at.next();
            hex(l)
        }
        Some(c) => Ok(c),
        None => Err("a class is not closed".into()),
    }
}

fn class(l: &mut Lexer<'_>) -> Result<T, String> {
    let neg = l.at.peek() == Some(&'^');
    if neg {
        l.at.next();
    }
    let mut items = Vec::new();
    while l.at.peek().is_some_and(|c| *c != ']') {
        let lo = atom(l)?;
        let mut hi = lo;
        if l.at.peek() == Some(&'-') {
            let mut ahead = l.at.clone();
            ahead.next();
            if ahead.peek().is_some_and(|c| *c != ']') {
                l.at.next();
                hi = atom(l)?;
            }
        }
        items.push((lo, hi));
    }
    l.at.next();
    Ok(T::Class(neg, items))
}

fn lex(text: &str) -> Result<Vec<T>, String> {
    let mut l = Lexer {
        at: text.chars().peekable(),
    };
    let mut out = Vec::new();
    while let Some(c) = l.at.next() {
        match c {
            c if c.is_whitespace() => {}
            '/' if l.at.peek() == Some(&'*') => {
                let mut prev = ' ';
                for c in l.at.by_ref() {
                    if prev == '*' && c == '/' {
                        break;
                    }
                    prev = c;
                }
            }
            '"' | '\'' => {
                let s: String = l.at.by_ref().take_while(|x| *x != c).collect();
                out.push(T::Str(s));
            }
            '#' if l.at.peek() == Some(&'x') => {
                l.at.next();
                out.push(T::Hex(hex(&mut l)?));
            }
            '[' => out.push(class(&mut l)?),
            c if c.is_ascii_alphanumeric() || c == '_' => {
                let mut id = c.to_string();
                while let Some(n) =
                    l.at.peek()
                        .copied()
                        .filter(|n| n.is_ascii_alphanumeric() || *n == '_')
                {
                    id.push(n);
                    l.at.next();
                }
                out.push(T::Id(id));
            }
            c => out.push(T::Sym(c)),
        }
    }
    Ok(out)
}

struct Parser {
    t: Vec<T>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&T> {
        self.t.get(self.at)
    }

    fn alt(&mut self) -> Result<E, String> {
        let mut all = vec![self.seq()?];
        while self.peek() == Some(&T::Sym('|')) {
            self.at += 1;
            all.push(self.seq()?);
        }
        Ok(match all.len() {
            1 => all.remove(0),
            _ => E::Alt(all),
        })
    }

    fn seq(&mut self) -> Result<E, String> {
        let mut all = Vec::new();
        while self.peek().is_some_and(|t| !matches!(t, T::Sym('|' | ')'))) {
            all.push(self.diff()?);
        }
        Ok(E::Seq(all))
    }

    fn diff(&mut self) -> Result<E, String> {
        let a = self.post()?;
        if self.peek() == Some(&T::Sym('-')) {
            self.at += 1;
            return Ok(E::Diff(Box::new(a), Box::new(self.post()?)));
        }
        Ok(a)
    }

    fn post(&mut self) -> Result<E, String> {
        let mut e = self.prim()?;
        while let Some(T::Sym(c @ ('*' | '+' | '?'))) = self.peek().cloned() {
            self.at += 1;
            e = match c {
                '*' => E::Rep(Box::new(e), None),
                '?' => E::Rep(Box::new(e), Some(1)),
                _ => E::Seq(vec![e.clone(), E::Rep(Box::new(e), None)]),
            };
        }
        Ok(e)
    }

    fn prim(&mut self) -> Result<E, String> {
        let t = self.peek().cloned().ok_or("a rule ends early")?;
        self.at += 1;
        match t {
            T::Str(s) => Ok(E::Lit(s)),
            T::Hex(c) => Ok(E::Lit(c.to_string())),
            T::Class(neg, items) => Ok(E::Class(neg, items)),
            T::Sym('(') => {
                let e = self.alt()?;
                self.close()?;
                Ok(e)
            }
            T::Id(id) if id == "EOF" => Ok(E::Eof),
            T::Id(id) if matches!(id.as_str(), "S" | "K") && self.peek() == Some(&T::Sym('(')) => {
                self.at += 1;
                let e = self.alt()?;
                self.close()?;
                Ok(E::Sem(Box::new(e)))
            }
            T::Id(id) => Ok(E::Ref(id)),
            T::Sym(c) => Err(format!("unexpected {c:?}")),
        }
    }

    fn close(&mut self) -> Result<(), String> {
        match self.peek() {
            Some(T::Sym(')')) => {
                self.at += 1;
                Ok(())
            }
            other => Err(format!("expected `)`, found {other:?}")),
        }
    }
}

/// The rules of one block, in order.
pub fn rules(block: &str) -> Result<Vec<(String, E)>, String> {
    let mut texts: Vec<(String, String)> = Vec::new();
    for line in block.lines() {
        match line.split_once("::=") {
            Some((name, rest)) if !name.trim().contains(' ') && !name.starts_with(' ') => {
                texts.push((name.trim().to_owned(), rest.to_owned()));
            }
            _ => match texts.last_mut() {
                Some(last) => {
                    last.1.push('\n');
                    last.1.push_str(line);
                }
                None => return Err(format!("text before a rule: {line:?}")),
            },
        }
    }
    let mut out = Vec::new();
    for (name, text) in texts {
        let mut p = Parser {
            t: lex(&text).map_err(|e| format!("{name}: {e}"))?,
            at: 0,
        };
        let e = p.alt().map_err(|e| format!("{name}: {e}"))?;
        if p.at != p.t.len() {
            return Err(format!("{name}: trailing text"));
        }
        out.push((name, e));
    }
    Ok(out)
}
