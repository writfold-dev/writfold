//! A reader of the declarations of the vocabulary language, used by tests
//! only: it turns a printed page back into the TOML files that say the
//! same, so that the product's own loader can compare the two. It reads
//! no rule, and nothing reads a `.vocab` file with it.
use super::lex::{Token, tokens};
use std::collections::BTreeMap;

/// The files of a vocabulary by path under `.writfold/vocabulary/`.
pub type Files = BTreeMap<String, String>;

struct Page {
    tokens: Vec<Token>,
    at: usize,
}

/// A TOML basic string.
pub fn toml(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn array(values: &[String]) -> String {
    let all: Vec<String> = values.iter().map(|v| toml(v)).collect();
    format!("[{}]", all.join(", "))
}

impl Page {
    fn peek(&self, n: usize) -> Option<&Token> {
        self.tokens.get(self.at + n)
    }

    fn sym(&mut self, sym: &str) -> bool {
        let here = matches!(self.peek(0), Some(Token::Sym(s)) if *s == sym);
        self.at += usize::from(here);
        here
    }

    fn is_word(&self, n: usize, word: &str) -> bool {
        matches!(self.peek(n), Some(Token::Word(w)) if w == word)
    }

    fn word(&mut self, word: &str) -> bool {
        let here = self.is_word(0, word);
        self.at += usize::from(here);
        here
    }

    fn want(&mut self, sym: &str) -> Result<(), String> {
        match self.sym(sym) {
            true => Ok(()),
            false => Err(format!("{sym} wanted, {:?} read", self.peek(0))),
        }
    }

    fn name(&mut self) -> Result<String, String> {
        self.at += 1;
        match self.tokens.get(self.at - 1) {
            Some(Token::Word(n) | Token::Quoted(n)) => Ok(n.clone()),
            other => Err(format!("a name wanted, {other:?} read")),
        }
    }

    fn names(&mut self, sep: &str) -> Result<Vec<String>, String> {
        let mut out = vec![self.name()?];
        while self.sym(sep) {
            out.push(self.name()?);
        }
        Ok(out)
    }

    fn text(&mut self) -> Result<String, String> {
        self.at += 1;
        match self.tokens.get(self.at - 1) {
            Some(Token::Text(t)) => Ok(t.clone()),
            other => Err(format!("a text wanted, {other:?} read")),
        }
    }

    fn int(&mut self) -> Option<i64> {
        let Some(Token::Int(n)) = self.peek(0) else {
            return None;
        };
        let n = *n;
        self.at += 1;
        Some(n)
    }
}

/// The alternatives of one value: the lines of a `[field.<key>]` table.
#[derive(Default)]
struct Type {
    ty: &'static str,
    lines: Vec<String>,
    allowed: Vec<String>,
    to: Vec<String>,
    null: bool,
}

/// One alternative; `false` when it was `null`.
fn alternative(p: &mut Page, t: &mut Type) -> Result<bool, String> {
    if let Some(Token::Text(_)) = p.peek(0) {
        t.ty = "string";
        t.allowed.push(toml(&p.text()?));
    } else if let Some(n) = p.int() {
        t.ty = "integer";
        t.allowed.push(n.to_string());
    } else if p.word("null") {
        t.null = true;
        return Ok(false);
    } else if p.word("text") {
        t.ty = "string";
        if p.sym("(") {
            t.lines.push(format!("format = {}", toml(&p.name()?)));
            p.want(")")?;
        }
    } else if p.word("int") {
        t.ty = "integer";
        let low = p.int();
        t.lines.extend(low.map(|n| format!("minimum = {n}")));
        if p.sym("..") {
            t.lines.extend(p.int().map(|n| format!("maximum = {n}")));
        }
    } else if p.word("bool") {
        t.ty = "boolean";
    } else if p.word("ref") {
        t.ty = "ref";
    } else {
        t.ty = "ref";
        t.to.push(p.name()?);
    }
    Ok(true)
}

/// A field's type: `list of` binds one alternative, or several in
/// brackets; `| null` outside them is of the whole value.
fn field(p: &mut Page) -> Result<String, String> {
    let mut t = Type::default();
    let list = p.is_word(0, "list") && p.is_word(1, "of");
    p.at += if list { 2 } else { 0 };
    let brackets = list && p.sym("(");
    alternative(p, &mut t)?;
    while brackets && p.sym("|") {
        alternative(p, &mut t)?;
    }
    if brackets {
        p.want(")")?;
    }
    while p.sym("|") {
        let value = alternative(p, &mut t)?;
        if list && value {
            return Err("write list of (a | b), or list of a | null".into());
        }
    }
    let mut out = Vec::new();
    match list {
        true => out.extend(["type = \"list\"".into(), format!("items = {}", toml(t.ty))]),
        false => out.push(format!("type = {}", toml(t.ty))),
    }
    out.extend(t.lines);
    if !t.allowed.is_empty() {
        out.push(format!("enum = [{}]", t.allowed.join(", ")));
    }
    if !t.to.is_empty() {
        out.push(format!("to = {}", array(&t.to)));
    }
    if t.null {
        out.push("nullable = true".into());
    }
    Ok(out.join("\n"))
}

/// Where the file of `qname` is, and its first lines.
fn file(dir: &str, schema: &str, key: &str, qname: &str) -> (String, String) {
    let short = qname.rsplit('/').next().unwrap_or(qname);
    let head = format!("schema = \"{schema}\"\n{key} = {}\n", toml(short));
    (format!("{dir}/{qname}.toml"), head)
}

fn add(out: &mut Files, path: String, body: String) -> Result<(), String> {
    match out.insert(path.clone(), body) {
        Some(_) => Err(format!("{path} is declared twice")),
        None => Ok(()),
    }
}

fn kind(p: &mut Page, out: &mut Files) -> Result<(), String> {
    let name = p.name()?;
    let (path, mut body) = file("kinds", "writfold-asset-kind/1", "kind", &name);
    let parent = if p.word("is") { Some(p.name()?) } else { None };
    body.push_str(&format!("description = {}\n", toml(&p.text()?)));
    body.extend(parent.map(|n| format!("is_a = {}\n", toml(&n))));
    p.want("{")?;
    let (mut required, mut tables) = (Vec::new(), Files::new());
    while !p.sym("}") {
        let typed = |p: &Page| matches!(p.peek(1), Some(Token::Sym(":" | "?")));
        if p.is_word(0, "lifecycle") && !typed(p) {
            p.at += 1;
            body.push_str(&format!("lifecycle = {}\n", toml(&p.name()?)));
            continue;
        }
        let alone = !typed(p);
        let key = p.name()?;
        let optional = p.sym("?");
        if !alone {
            p.want(":")?;
        }
        if !optional {
            required.push(key.clone());
        }
        if !alone && !p.word("any") {
            add(&mut tables, key, field(p)?)?;
        }
    }
    body.push_str(&format!("required = {}\n", array(&required)));
    for (key, table) in tables {
        body.push_str(&format!("\n[field.{}]\n{table}\n", toml(&key)));
    }
    add(out, path, body)
}

fn relation(p: &mut Page, out: &mut Files) -> Result<(), String> {
    let name = p.name()?;
    let (path, mut body) = file("relations", "writfold-relation/1", "relation", &name);
    p.want(":")?;
    let mut ends = Vec::new();
    loop {
        let from = p.names("|")?;
        p.want("->")?;
        ends.push((from, p.names("|")?));
        if !p.sym(",") {
            break;
        }
    }
    body.push_str(&format!("description = {}\n", toml(&p.text()?)));
    match ends.as_slice() {
        [(from, to)] => {
            for (key, side) in [("from", from), ("to", to)] {
                if side.as_slice() != ["any"] {
                    body.push_str(&format!("{key} = {}\n", array(side)));
                }
            }
        }
        many => {
            let pairs: Vec<String> = (many.iter())
                .map(|(a, b)| format!("{} -> {}", a.join("|"), b.join("|")))
                .collect();
            body.push_str(&format!("pairs = {}\n", array(&pairs)));
        }
    }
    if p.sym("{") {
        while !p.sym("}") {
            if p.word("lifecycle") {
                body.push_str(&format!("lifecycle = {}\n", toml(&p.name()?)));
                continue;
            }
            let count = if p.word("at") {
                p.at += 2;
                "at-most-one".to_owned()
            } else {
                p.name()?
            };
            p.at += 3;
            body.push_str(&format!("each_from = {}\n", toml(&count)));
        }
    }
    add(out, path, body)
}

/// Every declaration of a page.
pub fn read(page: &str) -> Result<Files, String> {
    let mut p = Page {
        tokens: tokens(page)?,
        at: 0,
    };
    let mut out = Files::new();
    while p.peek(0).is_some() {
        if p.word("kind") {
            kind(&mut p, &mut out)?;
        } else if p.word("relation") {
            relation(&mut p, &mut out)?;
        } else if p.word("lifecycle") {
            let name = p.name()?;
            let (path, head) = file("lifecycles", "writfold-lifecycle/1", "lifecycle", &name);
            p.want("{")?;
            let body = super::life::lifecycle(&mut p)?;
            add(&mut out, path, head + &body)?;
        } else {
            return Err(format!("a declaration wanted, {:?} read", p.peek(0)));
        }
    }
    Ok(out)
}

/// What the reader of a lifecycle needs of a page.
pub trait Words {
    fn sym(&mut self, sym: &str) -> bool;
    fn word(&mut self, word: &str) -> bool;
    fn next_is(&self, sym: &str) -> bool;
    fn words_ahead(&self, words: &[&str]) -> bool;
    fn skip(&mut self, n: usize);
    fn name(&mut self) -> Result<String, String>;
    fn names(&mut self) -> Result<Vec<String>, String>;
}

impl Words for Page {
    fn sym(&mut self, sym: &str) -> bool {
        Page::sym(self, sym)
    }

    fn word(&mut self, word: &str) -> bool {
        Page::word(self, word)
    }

    fn next_is(&self, sym: &str) -> bool {
        matches!(self.peek(1), Some(Token::Sym(s)) if *s == sym)
    }

    fn words_ahead(&self, words: &[&str]) -> bool {
        (words.iter().enumerate()).all(|(n, w)| self.is_word(n, w))
    }

    fn skip(&mut self, n: usize) {
        self.at += n;
    }

    fn name(&mut self) -> Result<String, String> {
        Page::name(self)
    }

    fn names(&mut self) -> Result<Vec<String>, String> {
        Page::names(self, ",")
    }
}
