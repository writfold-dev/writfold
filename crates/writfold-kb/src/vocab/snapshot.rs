//! The one typed snapshot of the asset and relationship records (#357,
//! RFC 2026-12-03-shared-record-semantics, slice 2), read once per
//! invocation: every relationship's ends resolved once (its `from` by
//! [`super::link_end`], law R; its `to` as the index resolved it), each
//! filed under the records its `from` may name, and the family's coverage:
//! one `account::Member` per asset and relationship file (judged when it
//! read, left over when it did not parse, its ID was claimed by an earlier
//! file, or a `kind`, `type`, `from` or `to` in it is not text) and one more
//! for an index that is behind or a read that failed. Nothing is stored.
//!
//! [`writfold_core::instance::interpret`] decides what a subject's ends over
//! one relation are, `out:R` and the counted place; `kb vocab check`
//! ([`super::counted`]) and `find --where` (`matching/eval.rs`) read its
//! answer from here, so they are never handed different facts. Tested IO.
use super::link_end::{From, Names};
use super::live::Closes;
use crate::index::IndexState;
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};
use writfold_core::account::{Member, whole};
use writfold_core::guard::Fact;
use writfold_core::instance::{self, Endpoint, Told};
use writfold_core::vocab::{Ask, Fit};

/// One relationship record, its ends resolved.
struct Raw {
    from: Endpoint,
    to: Endpoint,
    status: String,
    path: String,
    line: u32,
}

/// The snapshot: positions for every node a link names (assets first), the
/// links, and the coverage.
#[derive(Default)]
pub struct Snapshot {
    nodes: Vec<String>,
    at: HashMap<String, usize>,
    links: Vec<Raw>,
    /// The links of a type whose `from` may name a node, by `(type, node)`.
    by: HashMap<(String, usize), Vec<usize>>,
    /// The links of a type whose `from` cannot be told (may name any node).
    untold: HashMap<String, Vec<usize>>,
    maybe: Vec<usize>,
    members: Vec<Member>,
    /// Files of the family that did not read: unparsed, or an ID claimed twice.
    unread: usize,
    /// Files whose record has a word that is not text: left over, not linked.
    invalid: HashSet<String>,
    whole: bool,
}

/// What every reader takes of one subject over one relation.
pub struct Facts {
    /// `out:R` of the subject.
    pub out: Fact,
    /// The counted place, `Free` when nothing is asked.
    pub count: Fit,
    pub whole: bool,
    /// Each distinct end in the order met, with the file and line of each
    /// link that names it.
    pub ends: Vec<(String, Vec<(String, u32)>)>,
}

const FILES: &str = "SELECT f.path, f.parse_status = 'ok' AND f.path NOT IN (SELECT path FROM dups), \
    EXISTS (SELECT 1 FROM records r WHERE r.path = f.path AND ( \
      (r.kind = 'asset' AND json_type(r.extra, '$.kind') IS NOT NULL \
        AND json_type(r.extra, '$.kind') <> 'text') \
      OR (r.kind = 'relationship' AND (coalesce(json_type(r.extra, '$.type'), '') <> 'text' \
        OR coalesce(json_type(r.extra, '$.from'), '') <> 'text' \
        OR coalesce(json_type(r.extra, '$.to'), '') <> 'text')))) \
    FROM files f WHERE f.path GLOB 'inventory/assets/*' OR f.path GLOB 'inventory/relationships/*' \
    ORDER BY f.path";

const LINKS: &str = "SELECT json_extract(r.extra, '$.type'), json_extract(r.extra, '$.from'), \
    r.status, r.path, r.line, \
    (SELECT e.dst FROM edges e WHERE e.prov_path = r.path AND e.origin = 'authored' \
      ORDER BY e.dst, e.prov_line LIMIT 1), \
    (SELECT e.prov_line FROM edges e WHERE e.prov_path = r.path AND e.origin = 'authored' \
      ORDER BY e.dst, e.prov_line LIMIT 1) \
    FROM records r WHERE r.kind = 'relationship' AND r.path GLOB 'inventory/relationships/*' \
    AND r.path NOT IN (SELECT path FROM dups) \
    AND json_type(r.extra, '$.type') = 'text' AND json_type(r.extra, '$.from') = 'text' \
    AND json_type(r.extra, '$.to') = 'text' ORDER BY r.path";

impl Snapshot {
    /// Read the family at the index's snapshot.
    pub fn load(conn: &Connection, index: &IndexState) -> Self {
        let mut snap = Snapshot::default();
        if matches!(index, IndexState::Behind(_)) {
            snap.members.push(Member::Remainder);
        }
        if snap.read(conn).is_err() {
            snap.members.push(Member::Remainder);
        }
        snap.whole = whole(&snap.members);
        snap
    }

    fn read(&mut self, conn: &Connection) -> rusqlite::Result<()> {
        let mut assets =
            conn.prepare_cached("SELECT id FROM records WHERE kind = 'asset' ORDER BY id")?;
        for id in assets.query_map([], |r| r.get::<_, String>(0))? {
            self.node(&id?);
        }
        let mut files = conn.prepare_cached(FILES)?;
        let rows = files.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))?;
        for row in rows {
            let (path, read, invalid): (String, bool, bool) = row?;
            self.unread += usize::from(!read);
            self.members.push(match read && !invalid {
                true => Member::Judged,
                false => Member::Remainder,
            });
            if read && invalid {
                self.invalid.insert(path);
            }
        }
        self.relationships(conn)
    }

    fn relationships(&mut self, conn: &Connection) -> rusqlite::Result<()> {
        let mut st = conn.prepare_cached(LINKS)?;
        let rows = st.query_map([], |r| {
            Ok((
                (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
                r.get::<_, Option<String>>(2)?,
                (r.get::<_, String>(3)?, r.get::<_, u32>(4)?),
                (r.get::<_, Option<String>>(5)?, r.get::<_, Option<u32>>(6)?),
            ))
        })?;
        let mut names = Names::new(conn);
        for row in rows {
            let ((ty, from), status, (path, line), (dst, at)) = row?;
            let resolved = names.of(&from)?;
            let is_untold = resolved == From::Untold;
            let from = self.endpoint(resolved);
            let to = dst.map_or(Endpoint::Missing, |d| Endpoint::One(self.node(&d)));
            let k = self.links.len();
            if is_untold {
                self.untold.entry(ty.clone()).or_default().push(k);
            } else {
                for p in self.positions(from) {
                    self.by.entry((ty.clone(), p)).or_default().push(k);
                }
            }
            let status = status.unwrap_or_default();
            let line = at.unwrap_or(line);
            self.links.push(Raw {
                from,
                to,
                status,
                path,
                line,
            });
        }
        Ok(())
    }

    /// The position of a node, added when first met.
    fn node(&mut self, id: &str) -> usize {
        if let Some(&p) = self.at.get(id) {
            return p;
        }
        let p = self.nodes.len();
        self.nodes.push(id.to_owned());
        self.at.insert(id.to_owned(), p);
        p
    }

    fn endpoint(&mut self, from: From) -> Endpoint {
        match from {
            From::One(id) => Endpoint::One(self.node(&id)),
            From::Missing(_) => Endpoint::Missing,
            From::Untold => Endpoint::Ambiguous {
                at: usize::MAX,
                len: 1,
            },
            From::Ambiguous(ids) => {
                let at = self.maybe.len();
                for id in &ids {
                    let p = self.node(id);
                    self.maybe.push(p);
                }
                Endpoint::Ambiguous { at, len: ids.len() }
            }
        }
    }

    /// The nodes a `from` may name.
    fn positions(&self, from: Endpoint) -> Vec<usize> {
        match from {
            Endpoint::One(p) => vec![p],
            Endpoint::Missing => Vec::new(),
            Endpoint::Ambiguous { at, len } => {
                (self.maybe.iter().skip(at).take(len)).copied().collect()
            }
        }
    }

    /// Nothing of the family is left over (law U): "none" may be said.
    pub fn whole(&self) -> bool {
        self.whole
    }

    /// The asset and relationship files that did not read.
    pub fn unread(&self) -> usize {
        self.unread
    }

    /// Whether a file's record has a word that is not text (a remainder member).
    pub fn invalid(&self, path: &str) -> bool {
        self.invalid.contains(path)
    }

    /// The facts of `subject` over the relation `ty`, asked `ask`, whose
    /// links end as `closes` says: the kernel's answer, and the files that
    /// witness each end.
    pub fn facts(&self, subject: &str, ty: &str, ask: Option<Ask>, closes: &Closes) -> Facts {
        let s = self.at.get(subject).copied().unwrap_or(self.nodes.len());
        let mine = self
            .by
            .get(&(ty.to_owned(), s))
            .map_or(&[][..], Vec::as_slice);
        let untold = self.untold.get(ty).map_or(&[][..], Vec::as_slice);
        let raws: Vec<&Raw> = (mine.iter().chain(untold.iter()))
            .filter_map(|&k| self.links.get(k))
            .collect();
        let links: Vec<instance::Link> = (raws.iter())
            .map(|r| {
                let (closed, last) = closes.flags(&r.status);
                instance::Link {
                    rel: 0,
                    from: r.from,
                    to: r.to,
                    closed,
                    last,
                }
            })
            .collect();
        let told = Told {
            whole: self.whole,
            lifecycle: closes.told(),
        };
        let got = instance::interpret(&links, &self.maybe, s, 0, ask, told);
        Facts {
            out: got.out,
            count: got.count,
            whole: got.ends.whole,
            ends: self.witnessed(&raws, s, closes),
        }
    }

    /// The files of the links the kernel took an end from: from the
    /// subject, live and resolved.
    fn witnessed(
        &self,
        raws: &[&Raw],
        s: usize,
        closes: &Closes,
    ) -> Vec<(String, Vec<(String, u32)>)> {
        let mut seen: Vec<(String, Vec<(String, u32)>)> = Vec::new();
        for r in raws {
            let Endpoint::One(t) = r.to else { continue };
            if instance::from_is(&r.from, &self.maybe, s) != Fact::Met
                || closes.live(&r.status) != Fact::Met
            {
                continue;
            }
            let Some(name) = self.nodes.get(t) else {
                continue;
            };
            let at = (r.path.clone(), r.line);
            match seen.iter_mut().find(|(n, _)| n == name) {
                Some((_, files)) => files.push(at),
                None => seen.push((name.clone(), vec![at])),
            }
        }
        seen
    }
}
