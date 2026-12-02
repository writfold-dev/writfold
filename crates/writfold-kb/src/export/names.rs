//! The names `kb export` mints under its base (#330): one prefix per sort
//! of thing, so a kind, a key, a relation and a record never share an
//! IRI. The fixture of #329 writes the same names by hand. Tested IO.
use super::nt::{RDF, RDFS, SH, Term, iri, local};

/// The base every name is minted under.
pub struct Names {
    base: String,
}

impl Names {
    pub fn new(base: &str) -> Self {
        Names {
            base: base.to_owned(),
        }
    }

    fn under(&self, sort: &str, name: &str) -> Term {
        Term::Iri(format!("{}{sort}{}", self.base, local(name)))
    }

    /// A kind, as a class and a node shape.
    pub fn kind(&self, qname: &str) -> Term {
        self.under("kind:", qname)
    }

    /// A key of an asset record.
    pub fn field(&self, key: &str) -> Term {
        self.under("field:", key)
    }

    /// A relation, as the predicate of its direct edge.
    pub fn relation(&self, qname: &str) -> Term {
        self.under("relation:", qname)
    }

    /// The class of the relationship records of a relation.
    pub fn relationship(&self, qname: &str) -> Term {
        self.under("relationship:", qname)
    }

    pub fn asset(&self, id: &str) -> Term {
        self.under("asset:", id)
    }

    /// A relationship record, by its ID (`rel:<stem>`).
    pub fn record(&self, id: &str) -> Term {
        self.under("", id)
    }

    /// A predicate of a relationship record (`type`, `from`, `to`,
    /// `status`, `evidence`, `edge`).
    pub fn of_record(&self, key: &str) -> Term {
        self.under("record:", key)
    }
}

pub fn a() -> Term {
    iri(RDF, "type")
}

pub fn sh(term: &str) -> Term {
    iri(SH, term)
}

pub fn rdfs(term: &str) -> Term {
    iri(RDFS, term)
}
