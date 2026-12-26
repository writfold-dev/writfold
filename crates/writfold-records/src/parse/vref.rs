//! A vocabulary reference (`VRef` of `docs/writfold/vocabulary-grammar.md`,
//! #306): `kind:service`, `relation:owned-by`, `lifecycle:service`, and
//! with a part `kind:service#field:latency_budget_ms`,
//! `lifecycle:service#state:active`, `lifecycle:service#edge:a->b`,
//! `relation:owned-by#end:to`. This is the string a `kind=vocab` citation
//! carries in `id=` and the target `uses` and `context` take. Tested
//! parsing: nothing is decided here.
use std::fmt;
use writfold_sources::defs::is_slug;

pub const KINDS: &str = ".writfold/vocabulary/kinds";
pub const RELATIONS: &str = ".writfold/vocabulary/relations";
pub const LIFECYCLES: &str = ".writfold/vocabulary/lifecycles";

/// A subdirectory name that opens a namespace: a slug.
pub fn is_namespace(word: &str) -> bool {
    is_slug(word)
}

/// A name a file writes: slugs joined with `/` (`infra/service`).
pub fn is_qname(word: &str) -> bool {
    word.split('/').all(is_namespace)
}

/// Which of the three declarations a reference names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sort {
    Kind,
    Relation,
    Lifecycle,
}

impl Sort {
    pub fn word(self) -> &'static str {
        match self {
            Sort::Kind => "kind",
            Sort::Relation => "relation",
            Sort::Lifecycle => "lifecycle",
        }
    }

    /// The directory under `.writfold/vocabulary/` of the sort.
    pub fn dir(self) -> &'static str {
        match self {
            Sort::Kind => KINDS,
            Sort::Relation => RELATIONS,
            Sort::Lifecycle => LIFECYCLES,
        }
    }
}

/// Which end of a relation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    From,
    To,
}

/// The part of a declaration a reference names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Part {
    Field(String),
    State(String),
    Edge(String, String),
    End(End),
}

/// A reference: the declaration and, optionally, a part of it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VRef {
    pub sort: Sort,
    pub name: String,
    pub part: Option<Part>,
}

impl fmt::Display for VRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.sort.word(), self.name)?;
        match &self.part {
            None => Ok(()),
            Some(Part::Field(k)) => write!(f, "#field:{k}"),
            Some(Part::State(s)) => write!(f, "#state:{s}"),
            Some(Part::Edge(a, b)) => write!(f, "#edge:{a}->{b}"),
            Some(Part::End(End::From)) => write!(f, "#end:from"),
            Some(Part::End(End::To)) => write!(f, "#end:to"),
        }
    }
}

impl VRef {
    /// The graph node a citation of this reference is an edge to:
    /// `<sort>:<name>`, the declaration whatever the part.
    pub fn node(&self) -> String {
        format!("{}:{}", self.sort.word(), self.name)
    }

    /// The part as words: its kind, the plural of it, and what was written
    /// (`edge`, `edges`, `active -> retire`).
    pub fn part_words(&self) -> (&'static str, &'static str, String) {
        match &self.part {
            Some(Part::Field(k)) => ("field", "fields", k.clone()),
            Some(Part::State(s)) => ("state", "states", s.clone()),
            Some(Part::Edge(a, b)) => ("edge", "edges", format!("{a} -> {b}")),
            Some(Part::End(_)) | None => ("end", "ends", String::new()),
        }
    }
}

/// What a well-formed `id=` looks like, for the diagnostic that says so.
pub const FORM: &str =
    "<kind|relation|lifecycle>:<name>[#field:KEY|#state:WORD|#edge:A->B|#end:from|#end:to]";

fn key(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn state(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-'))
}

fn part(sort: Sort, text: &str) -> Option<Part> {
    let (what, rest) = text.split_once(':')?;
    match (sort, what) {
        (Sort::Kind, "field") if key(rest) => Some(Part::Field(rest.to_owned())),
        (Sort::Lifecycle, "state") if state(rest) => Some(Part::State(rest.to_owned())),
        (Sort::Lifecycle, "edge") => {
            let (a, b) = rest.split_once("->")?;
            (state(a) && state(b)).then(|| Part::Edge(a.to_owned(), b.to_owned()))
        }
        (Sort::Relation, "end") => match rest {
            "from" => Some(Part::End(End::From)),
            "to" => Some(Part::End(End::To)),
            _ => None,
        },
        _ => None,
    }
}

/// Read a reference; `None` when `text` is not one.
pub fn parse(text: &str) -> Option<VRef> {
    let (sort, rest) = text.split_once(':')?;
    let sort = match sort {
        "kind" => Sort::Kind,
        "relation" => Sort::Relation,
        "lifecycle" => Sort::Lifecycle,
        _ => return None,
    };
    let (name, tail) = match rest.split_once('#') {
        Some((name, tail)) => (name, Some(tail)),
        None => (rest, None),
    };
    if !is_qname(name) {
        return None;
    }
    let part = match tail {
        Some(tail) => Some(part(sort, tail)?),
        None => None,
    };
    Some(VRef {
        sort,
        name: name.to_owned(),
        part,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_reads_and_prints_back() {
        for text in [
            "kind:service",
            "kind:infra/service",
            "relation:owned-by",
            "lifecycle:service",
            "kind:service#field:latency_budget_ms",
            "lifecycle:service#state:deprecated",
            "lifecycle:service#edge:deprecated->retired",
            "relation:owned-by#end:to",
            "relation:owned-by#end:from",
        ] {
            assert_eq!(parse(text).map(|r| r.to_string()).as_deref(), Some(text));
        }
    }

    #[test]
    fn what_is_not_a_reference_is_none() {
        for text in [
            "",
            "kind:",
            "kind:Service",
            "kind:a//b",
            "thing:service",
            "service",
            "kind:service#",
            "kind:service#state:x",
            "lifecycle:service#field:x",
            "lifecycle:service#edge:a",
            "lifecycle:service#edge:->b",
            "relation:r#end:middle",
            "kind:service#field:a b",
        ] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn the_node_is_the_declaration() {
        let r = parse("lifecycle:service#edge:a->b");
        assert_eq!(r.map(|r| r.node()).as_deref(), Some("lifecycle:service"));
    }
}
