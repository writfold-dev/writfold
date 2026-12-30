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
use writfold_core::rule::view::{FileLinkTerm, ViewSlot, file_bin_t, live_t, of_bool, or_t, res_t};
use writfold_core::vocab::{Ask, Fit};
use writfold_records::layout::parse_link_filename;

/// One relationship record, its ends resolved.
struct Raw {
    from: Endpoint,
    to: Endpoint,
    status: String,
    path: String,
    line: u32,
    unread: bool,
}

/// One unread canonical relationship file, bounding its doubt to its path's triple (#1757).
struct UnreadLink {
    rel: String,
    from: From,
    to: From,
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
    /// Unread canonical relationship files for bounded `out:`/`in:` doubt (#1757).
    unread_links: Vec<UnreadLink>,
    maybe: Vec<usize>,
    members: Vec<Member>,
    asset_members: Vec<Member>,
    link_members: Vec<Member>,
    /// Files of the family that did not read: unparsed, or an ID claimed twice.
    unread: usize,
    /// Files whose record has a word that is not text: left over, not linked.
    invalid: HashSet<String>,
    whole: bool,
    assets_whole: bool,
    links_whole: bool,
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
            snap.asset_members.push(Member::Remainder);
            snap.link_members.push(Member::Remainder);
        }
        if snap.read(conn).is_err() {
            snap.members.push(Member::Remainder);
            snap.asset_members.push(Member::Remainder);
            snap.link_members.push(Member::Remainder);
        }
        snap.whole = whole(&snap.members);
        snap.assets_whole = whole(&snap.asset_members);
        snap.links_whole = whole(&snap.link_members);
        snap
    }

    fn read(&mut self, conn: &Connection) -> rusqlite::Result<()> {
        let mut assets =
            conn.prepare_cached("SELECT id FROM records WHERE kind = 'asset' ORDER BY id")?;
        for id in assets.query_map([], |r| r.get::<_, String>(0))? {
            self.node(&id?);
        }
        let mut unread_rel_paths: Vec<String> = Vec::new();
        let mut files = conn.prepare_cached(FILES)?;
        let rows = files.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))?;
        for row in rows {
            let (path, read, invalid): (String, bool, bool) = row?;
            self.unread += usize::from(!read);
            let ok = read && !invalid;
            let member = if ok {
                Member::Judged
            } else {
                Member::Remainder
            };
            self.members.push(member);
            if path.starts_with("inventory/assets/") {
                self.asset_members.push(member);
            } else if ok {
                self.link_members.push(Member::Judged);
            } else {
                unread_rel_paths.push(path.clone());
            }
            if read && invalid {
                self.invalid.insert(path);
            }
        }
        self.relationships(conn, &unread_rel_paths)
    }

    fn relationships(
        &mut self,
        conn: &Connection,
        unread_rel_paths: &[String],
    ) -> rusqlite::Result<()> {
        let mut names = Names::new(conn);
        for path in unread_rel_paths {
            let filename = path.rsplit('/').next().unwrap_or(path);
            if let Some((ty, from_tok, to_tok)) = parse_link_filename(filename) {
                let from_res = names.of(&from_tok)?;
                let to_res = names.of(&to_tok)?;
                let is_untold = from_res == From::Untold;
                let from_ep = self.endpoint(from_res.clone());
                let to_ep = self.endpoint(to_res.clone());
                let k = self.links.len();
                if is_untold {
                    self.untold.entry(ty.clone()).or_default().push(k);
                } else {
                    for p in self.positions(from_ep) {
                        self.by.entry((ty.clone(), p)).or_default().push(k);
                    }
                }
                self.links.push(Raw {
                    from: from_ep,
                    to: to_ep,
                    status: String::new(),
                    path: path.clone(),
                    line: 1,
                    unread: true,
                });
                self.unread_links.push(UnreadLink {
                    rel: ty,
                    from: from_res,
                    to: to_res,
                });
            } else {
                // Non-canonical relationship filename: triple unknown, drops links_whole.
                self.link_members.push(Member::Remainder);
            }
        }
        let mut st = conn.prepare_cached(LINKS)?;
        let rows = st.query_map([], |r| {
            Ok((
                (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
                r.get::<_, Option<String>>(2)?,
                (r.get::<_, String>(3)?, r.get::<_, u32>(4)?),
                (r.get::<_, Option<String>>(5)?, r.get::<_, Option<u32>>(6)?),
            ))
        })?;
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
                unread: false,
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

    /// Every asset file read and is valid, and the index is current (#1757).
    pub fn assets_whole(&self) -> bool {
        self.assets_whole
    }

    /// Every unreadable relationship file has a canonical name whose doubt is
    /// bounded to its own triple, and the index is current (#1757).
    pub fn links_whole(&self) -> bool {
        self.links_whole
    }

    /// Whether an unread canonical relationship file of `rel` may match
    /// `(subject, end)` in direction `out` (#1757, `rule::view::file_bin_t`).
    pub fn has_unread_link(&self, out: bool, rel: &str, subject: &str, end: Option<&str>) -> bool {
        let terms: Vec<FileLinkTerm> = self
            .unread_links
            .iter()
            .map(|u| {
                let (src_match, dst_match) = if out {
                    let sm = from_match(&u.from, subject);
                    let dm = match end {
                        Some(target) => from_match(&u.to, target),
                        None => of_bool(true),
                    };
                    (sm, dm)
                } else {
                    let dm = from_match(&u.to, subject);
                    let sm = match end {
                        Some(source) => from_match(&u.from, source),
                        None => of_bool(true),
                    };
                    (sm, dm)
                };
                FileLinkTerm {
                    same_rel: u.rel == rel,
                    live: live_t(ViewSlot::Unread, false, self.links_whole),
                    src_match,
                    dst_match,
                }
            })
            .collect();
        file_bin_t(true, &terms) != Fact::Unmet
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
        let mut parsed_links: Vec<instance::Link> = Vec::new();
        let mut unread_terms: Vec<FileLinkTerm> = Vec::new();
        let mut has_unread_for_subject = false;
        for r in &raws {
            let src_match = instance::from_is(&r.from, &self.maybe, s);
            if r.unread {
                let live = live_t(ViewSlot::Unread, false, self.links_whole);
                if src_match != Fact::Unmet {
                    has_unread_for_subject = true;
                }
                unread_terms.push(FileLinkTerm {
                    same_rel: true,
                    live,
                    src_match,
                    dst_match: of_bool(true),
                });
            } else {
                let (closed, last) = closes.flags(&r.status);
                parsed_links.push(instance::Link {
                    rel: 0,
                    from: r.from,
                    to: r.to,
                    closed,
                    last,
                });
            }
        }
        let local_whole = self.links_whole && !has_unread_for_subject;
        let told = Told {
            whole: local_whole,
            lifecycle: closes.told(),
        };
        let got = instance::interpret(&parsed_links, &self.maybe, s, 0, ask, told);
        let file_out = file_bin_t(self.links_whole, &unread_terms);
        let out = or_t(got.out, file_out);
        let parsed_raws: Vec<&Raw> = raws.into_iter().filter(|r| !r.unread).collect();
        Facts {
            out,
            count: got.count,
            whole: got.ends.whole,
            ends: self.witnessed(&parsed_raws, s, closes),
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

/// Match a resolved link token against `target` through `rule::view::res_t` (#1757).
fn from_match(from: &From, target: &str) -> Fact {
    match from {
        From::One(id) | From::Missing(id) => res_t(ViewSlot::Read, true, id == target, true, false),
        From::Ambiguous(ids) => {
            if ids.iter().any(|x| x == target) {
                res_t(ViewSlot::Unread, false, false, false, false)
            } else {
                res_t(ViewSlot::Read, true, false, true, false)
            }
        }
        From::Untold => res_t(ViewSlot::Unread, false, false, false, false),
    }
}
