//! What the reader returns: the entries of one file, in file order, each
//! key and value with its byte span.
use writfold_domain::diag::Span;

/// A value with the bytes it was read from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Spanned<T> {
    pub value: T,
    pub span: Span,
}

/// A string's decoded text; `plain` when no escape was decoded, so an
/// offset into the text is an offset into the file after the quote.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Text {
    pub text: String,
    pub plain: bool,
}

impl Spanned<Text> {
    pub fn str(&self) -> &str {
        &self.value.text
    }

    /// The span of `len` bytes at byte `offset` of the decoded text; the
    /// whole string when an escape was decoded.
    pub fn sub(&self, offset: usize, len: usize) -> Span {
        // Offsets are inside one in-memory text: saturating never differs.
        let start = usize::try_from(self.span.start)
            .unwrap_or(0)
            .saturating_add(1)
            .saturating_add(offset);
        match self.value.plain && offset.saturating_add(len) <= self.value.text.len() {
            true => Span::new(start, start.saturating_add(len)),
            false => self.span,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    Str(Text),
    Int(i64),
    List(Vec<Spanned<Text>>),
    /// An array of integers (`unknown_exit = [127]`, #238).
    Ints(Vec<Spanned<i64>>),
    /// `true` or `false`; read only where a schema allows tables
    /// ([`super::toml::Dialect::Tables`]).
    Bool(bool),
}

impl Value {
    /// `a string`, `an integer`, `an array`.
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Str(_) => "a string",
            Value::Int(_) => "an integer",
            Value::List(_) => "an array",
            Value::Ints(_) => "an array of integers",
            Value::Bool(_) => "a boolean",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Slot {
    Value(Spanned<Value>),
    /// A syntax error was reported here.
    Broken,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub key: Spanned<String>,
    pub value: Slot,
}

/// One `[a.b]` table: its name as the segments written, its header's
/// span and its entries, in file order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Table {
    pub path: Vec<Spanned<String>>,
    pub header: Span,
    pub entries: Vec<Entry>,
    /// Written `[[name]]` (a [`super::toml::Dialect::Rows`] file): one of
    /// several tables of the name, each its own.
    pub row: bool,
}

impl Table {
    /// `field.latency`, the segments joined as written in the header.
    pub fn name(&self) -> String {
        let parts: Vec<&str> = self.path.iter().map(|p| p.value.as_str()).collect();
        parts.join(".")
    }

    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key.value == key)
    }
}

/// The entries of one file, in file order: the top-level ones, then the
/// tables (none unless the schema allows them).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Doc {
    pub entries: Vec<Entry>,
    pub tables: Vec<Table>,
}

impl Doc {
    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key.value == key)
    }

    /// Every `[[name]]` row, in file order.
    pub fn rows(&self, name: &str) -> impl Iterator<Item = (usize, &Table)> {
        let same =
            move |t: &Table| t.row && matches!(t.path.as_slice(), [only] if only.value == name);
        self.tables.iter().enumerate().filter(move |(_, t)| same(t))
    }

    /// The table whose header names exactly `path`.
    pub fn table(&self, path: &[&str]) -> Option<&Table> {
        let same = |t: &&Table| {
            t.path.len() == path.len() && t.path.iter().zip(path).all(|(a, b)| a.value == *b)
        };
        self.tables.iter().find(same)
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
}
