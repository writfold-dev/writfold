//! Incoming-link (`each_to` / `interpret_to`) and unread-link helpers on [`Snapshot`] (#1757, #1815).
use super::link_end::From;
use super::live::Closes;
use super::snapshot::{Facts, Snapshot};
use writfold_core::guard::Fact;
use writfold_core::instance::{self, Endpoint, Told};
use writfold_core::rule::view::{FileLinkTerm, ViewSlot, file_bin_t, live_t, of_bool, res_t};
use writfold_core::vocab::Ask;

impl Snapshot {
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

    /// Incoming facts of `subject` over relation `ty` (`each_to` / `source per target`, #1756, #1815),
    /// decided by proved `writfold_core::instance::interpret_to`.
    pub fn facts_to(&self, subject: &str, ty: &str, ask: Option<Ask>, closes: &Closes) -> Facts {
        let s = self.at.get(subject).copied().unwrap_or(self.nodes.len());
        let mut parsed_links: Vec<instance::Link> = Vec::new();
        let mut raw_in = Vec::new();
        for (rel_ty, idxs) in &self.by {
            if rel_ty.0 != ty {
                continue;
            }
            for &k in idxs {
                if let Some(r) = self.links.get(k)
                    && !r.unread
                {
                    let (closed, last) = closes.flags(&r.status);
                    parsed_links.push(instance::Link {
                        rel: 0,
                        from: r.from,
                        to: r.to,
                        closed,
                        last,
                    });
                    if r.to == Endpoint::One(s) {
                        raw_in.push(r);
                    }
                }
            }
        }
        let has_unread = self.has_unread_link(false, ty, subject, None);
        let told = Told {
            whole: self.links_whole && !has_unread,
            lifecycle: closes.told(),
        };
        let got = instance::interpret_to(&parsed_links, &self.maybe, s, 0, ask, told);
        let mut ends: Vec<(String, Vec<(String, u32)>)> = Vec::new();
        for r in raw_in {
            if closes.live(&r.status) != Fact::Met {
                continue;
            }
            let Endpoint::One(f) = r.from else { continue };
            let Some(name) = self.nodes.get(f) else {
                continue;
            };
            let at = (r.path.clone(), r.line);
            match ends.iter_mut().find(|(n, _)| n == name) {
                Some((_, files)) => files.push(at),
                None => ends.push((name.clone(), vec![at])),
            }
        }
        Facts {
            out: got.out,
            count: got.count,
            whole: got.ends.whole,
            ends,
        }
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
