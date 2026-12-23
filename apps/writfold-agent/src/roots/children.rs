//! `[model] children` (#975): the models a child may run on, a list of
//! inline tables that may be written over several lines:
//!
//! ```toml
//! [model]
//! children = [
//!   { id = "gpt-small", efforts = ["low", "medium"], note = "fast" },
//!   { id = "gpt-main" },
//! ]
//! ```
//!
//! Anything it does not understand is an error: the list decides what the
//! operator is billed for.
use writfold_harness::children::Listed;

const MOST_NOTE: usize = 160;

/// The text after `children =`, taking more lines until its brackets close.
pub(super) fn gather<'a>(
    first: &str,
    lines: &mut impl Iterator<Item = (usize, &'a str)>,
) -> Result<String, String> {
    let mut text = uncommented(first);
    while depth(&text) > 0 {
        let (_, line) = lines.next().ok_or("the list is not closed")?;
        text.push(' ');
        text.push_str(&uncommented(line));
    }
    Ok(text)
}

/// The characters of `line` with whether each is inside a string.
fn marked(line: &str) -> impl Iterator<Item = (char, bool)> {
    let mut inside = false;
    line.chars().map(move |c| {
        let was = inside;
        inside ^= c == '"';
        (c, was)
    })
}

/// `line` without a comment that starts outside a string.
fn uncommented(line: &str) -> String {
    let kept = marked(line).take_while(|(c, inside)| *inside || *c != '#');
    kept.map(|(c, _)| c).collect()
}

/// How many brackets are open at the end of `text`.
fn depth(text: &str) -> usize {
    marked(text)
        .filter(|(_, inside)| !inside)
        .fold(0_usize, |open, (c, _)| match c {
            '[' => open.saturating_add(1),
            ']' => open.saturating_sub(1),
            _ => open,
        })
}

struct Scan<'a>(std::iter::Peekable<std::str::Chars<'a>>);

impl Scan<'_> {
    fn space(&mut self) {
        while self.0.next_if(|c| c.is_whitespace()).is_some() {}
    }

    fn eat(&mut self, want: char) -> bool {
        self.space();
        self.0.next_if_eq(&want).is_some()
    }

    fn need(&mut self, want: char) -> Result<(), String> {
        match self.eat(want) {
            true => Ok(()),
            false => Err(format!("`children`: a `{want}` is missing")),
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.need('"')?;
        let mut text = String::new();
        loop {
            match self.0.next() {
                Some('"') => return Ok(text),
                Some('\\') | None => {
                    return Err("`children`: a plain quoted string".to_owned());
                }
                Some(c) if c.is_control() => {
                    return Err("`children`: a plain quoted string".to_owned());
                }
                Some(c) => text.push(c),
            }
        }
    }

    /// Items between `open` and `close`, separated by commas.
    fn each(
        &mut self,
        (open, close): (char, char),
        mut item: impl FnMut(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.need(open)?;
        loop {
            if self.eat(close) {
                return Ok(());
            }
            item(self)?;
            if !self.eat(',') {
                return self.need(close);
            }
        }
    }

    fn key(&mut self) -> String {
        self.space();
        std::iter::from_fn(|| self.0.next_if(char::is_ascii_alphabetic)).collect()
    }

    fn row(&mut self) -> Result<Listed, String> {
        let mut row = Listed::default();
        self.each(('{', '}'), |scan| {
            let key = scan.key();
            scan.need('=')?;
            match key.as_str() {
                "id" => row.id = scan.string()?,
                "note" => row.note = Some(scan.string()?),
                "efforts" => {
                    let mut words = Vec::new();
                    scan.each(('[', ']'), |scan| {
                        words.push(scan.string()?);
                        Ok(())
                    })?;
                    row.efforts = Some(words);
                }
                _ => return Err(format!("`{key}` is not a key of a child's model")),
            }
            Ok(())
        })?;
        if row.id.is_empty() || row.id.contains(char::is_whitespace) {
            return Err("`children`: each model has an `id`, one word".to_owned());
        }
        let long = row
            .note
            .as_ref()
            .is_some_and(|n| n.chars().count() > MOST_NOTE);
        if long {
            return Err(format!("`note` is at most {MOST_NOTE} characters"));
        }
        Ok(row)
    }
}

/// The list in `text`; a model named twice is refused.
pub(super) fn read(text: &str) -> Result<Vec<Listed>, String> {
    let mut scan = Scan(text.chars().peekable());
    let mut rows: Vec<Listed> = Vec::new();
    scan.each(('[', ']'), |scan| {
        let row = scan.row()?;
        if rows.iter().any(|held| held.id == row.id) {
            return Err(format!("`children` names {} twice", row.id));
        }
        rows.push(row);
        Ok(())
    })?;
    scan.space();
    match scan.0.next() {
        None => Ok(rows),
        Some(_) => Err("`children`: nothing may follow the list".to_owned()),
    }
}
