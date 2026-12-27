//! The kinds as a tree (#283): each kind file's `is_a` read as the
//! kernel's [`Up`] (a root, a parent that read, or one that did not read
//! or does not exist), so [`writfold_core::vocab::is_a`] can search up it.
//! A record of a subkind is judged against its ancestors too, and takes
//! the lifecycle of the nearest kind that names one (owner question 3 of
//! #320). Tested IO: the search is the kernel's.
use super::Vocabulary;
use super::names::Found;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Up, is_a};

/// What [`Vocabulary::lifecycle_of`] found.
pub enum Taken<'a> {
    /// The lifecycle's name and the namespace of the kind that wrote it.
    Named(&'a str, &'a str),
    /// No kind of a whole chain names one.
    Nowhere,
    /// The chain is cut and the part that read names none.
    Untold,
}

impl Vocabulary {
    /// One [`Up`] per kind file, in the order of `kinds.files`. An
    /// `is_a` resolves in the namespace of the file that wrote it.
    pub fn up(&self) -> &[Up] {
        self.up.get_or_init(|| {
            let step = |f: &super::Parsed<super::Kind>| {
                let Ok(kind) = &f.value else {
                    return Up::Unread;
                };
                let Some(parent) = &kind.is_a else {
                    return Up::Root;
                };
                match self.kinds.find(&f.ns, &parent.value) {
                    // `Unlisted` among the rest: the chain is cut there.
                    Found::One(at) => Up::Parent(at),
                    _ => Up::Unread,
                }
            };
            self.kinds.files.iter().map(step).collect()
        })
    }

    /// Kind `at` and the kinds above it, nearest first (each once, so a
    /// loop ends), and whether the chain reads whole up to a root.
    pub fn chain(&self, at: usize) -> (Vec<usize>, bool) {
        let up = self.up();
        let mut out = Vec::new();
        let mut here = at;
        while !out.contains(&here) {
            out.push(here);
            match up.get(here) {
                Some(Up::Parent(parent)) => here = *parent,
                _ => break,
            }
        }
        let nothing = vec![false; up.len()];
        let whole = matches!(is_a(up, &nothing, at), Fact::Unmet);
        (out, whole)
    }

    /// The lifecycle kind `at` takes: the nearest in its chain that
    /// names one. A chain that does not read to a root and names none may
    /// name one where it was cut (#1659).
    pub fn lifecycle_of(&self, at: usize) -> Taken<'_> {
        let (chain, whole) = self.chain(at);
        let named = chain.into_iter().find_map(|i| {
            let file = self.kinds.files.get(i)?;
            let kind = file.value.as_ref().ok()?;
            Some(Taken::Named(kind.lifecycle.as_deref()?, file.ns.as_str()))
        });
        named.unwrap_or(match whole {
            true => Taken::Nowhere,
            false => Taken::Untold,
        })
    }
}
