//! Three-valued file-reader kernels (`Calculus.Rule.{aliasT,resT,liveT,orT,fileBinT,fieldBinT,unT}`, #1757).
//!
//! Pure kernels turning record and relationship file slots (`Absent`, `Unread`, `Read`)
//! into three-valued `Fact`s so unread files bound doubt to the exact names their paths carry.

use crate::guard::Fact;

use super::{and_t, not_t};

/// What the reader has of one path slot (`Calculus.Rule.Slot`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ViewSlot {
    Absent,
    Unread,
    Read,
}

/// One listed relationship file term for `file_bin_t`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FileLinkTerm {
    pub same_rel: bool,
    pub live: Fact,
    pub src_match: Fact,
    pub dst_match: Fact,
}

/// One field-reference term of a record body for `field_bin_t`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FieldRefTerm {
    pub same_rel: bool,
    pub dst_match: Fact,
}

/// Lift a boolean into a told `Fact` (`Calculus.Rule.ofBool`).
pub fn of_bool(b: bool) -> Fact {
    if b { Fact::Met } else { Fact::Unmet }
}

/// "Alias `t` names `a`": told only on a settled KB (`Calculus.Rule.aliasT`).
pub fn alias_t(settled: bool, alias_holds: bool) -> Fact {
    if settled {
        of_bool(alias_holds)
    } else {
        Fact::Unknown
    }
}

/// "Token `t` names record `a`": ID before alias; `Unknown` while `t`'s slot is unread
/// (`Calculus.Rule.resT`).
pub fn res_t(slot: ViewSlot, valid: bool, same_id: bool, settled: bool, alias_holds: bool) -> Fact {
    match slot {
        ViewSlot::Read => {
            if valid {
                of_bool(same_id)
            } else {
                alias_t(settled, alias_holds)
            }
        }
        ViewSlot::Unread => Fact::Unknown,
        ViewSlot::Absent => alias_t(settled, alias_holds),
    }
}

/// "Relationship file of this triple is a live link" (`Calculus.Rule.liveT`).
pub fn live_t(slot: ViewSlot, live: bool, links_whole: bool) -> Fact {
    match slot {
        ViewSlot::Read => of_bool(live),
        ViewSlot::Unread => Fact::Unknown,
        ViewSlot::Absent => {
            if links_whole {
                Fact::Unmet
            } else {
                Fact::Unknown
            }
        }
    }
}

/// Three-valued disjunction (`Calculus.Rule.orT`).
pub fn or_t(a: Fact, b: Fact) -> Fact {
    not_t(and_t(not_t(a), not_t(b)))
}

/// Link by relationship files: `Met` if any listed file matches and is live;
/// `Unmet` only if `links_whole` and every term is `Unmet`; else `Unknown`
/// (`Calculus.Rule.fileBinT`).
pub fn file_bin_t(links_whole: bool, terms: &[FileLinkTerm]) -> Fact {
    let mut all_no = true;
    let mut i = 0;
    while i < terms.len() {
        let t = terms[i];
        let v = if t.same_rel {
            and_t(and_t(t.live, t.src_match), t.dst_match)
        } else {
            Fact::Unmet
        };
        match v {
            Fact::Met => return Fact::Met,
            Fact::Unmet => {}
            Fact::Unknown => all_no = false,
        }
        i += 1;
    }
    if links_whole && all_no {
        Fact::Unmet
    } else {
        Fact::Unknown
    }
}

/// Link by a field of record `a`: `Unknown` while `a`'s file is unread
/// (`Calculus.Rule.fieldBinT`).
pub fn field_bin_t(slot: ViewSlot, valid: bool, settled: bool, refs: &[FieldRefTerm]) -> Fact {
    match slot {
        ViewSlot::Read => {
            if !valid {
                return Fact::Unmet;
            }
            let mut all_no = true;
            let mut i = 0;
            while i < refs.len() {
                let r = refs[i];
                let v = if r.same_rel { r.dst_match } else { Fact::Unmet };
                match v {
                    Fact::Met => return Fact::Met,
                    Fact::Unmet => {}
                    Fact::Unknown => all_no = false,
                }
                i += 1;
            }
            if all_no { Fact::Unmet } else { Fact::Unknown }
        }
        ViewSlot::Unread => Fact::Unknown,
        ViewSlot::Absent => {
            if settled {
                Fact::Unmet
            } else {
                Fact::Unknown
            }
        }
    }
}

/// Unary atom of a record name (`Calculus.Rule.unT`).
pub fn un_t(slot: ViewSlot, valid: bool, is_record_pred: bool, atom: bool, settled: bool) -> Fact {
    match slot {
        ViewSlot::Read => of_bool(valid && (is_record_pred || atom)),
        ViewSlot::Unread => Fact::Unknown,
        ViewSlot::Absent => {
            if settled {
                Fact::Unmet
            } else {
                Fact::Unknown
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unread_slots_stay_unknown_and_settled_gates_aliases() {
        assert_eq!(alias_t(false, true), Fact::Unknown);
        assert_eq!(alias_t(true, true), Fact::Met);
        assert_eq!(alias_t(true, false), Fact::Unmet);

        assert_eq!(
            res_t(ViewSlot::Unread, false, false, true, true),
            Fact::Unknown
        );
        assert_eq!(res_t(ViewSlot::Read, true, true, false, false), Fact::Met);
        assert_eq!(res_t(ViewSlot::Read, true, false, false, true), Fact::Unmet);
        assert_eq!(
            res_t(ViewSlot::Absent, false, false, false, true),
            Fact::Unknown
        );
        assert_eq!(res_t(ViewSlot::Absent, false, false, true, true), Fact::Met);

        assert_eq!(live_t(ViewSlot::Unread, false, true), Fact::Unknown);
        assert_eq!(live_t(ViewSlot::Absent, false, false), Fact::Unknown);
        assert_eq!(live_t(ViewSlot::Absent, false, true), Fact::Unmet);
        assert_eq!(live_t(ViewSlot::Read, true, false), Fact::Met);

        assert_eq!(
            file_bin_t(
                true,
                &[FileLinkTerm {
                    same_rel: true,
                    live: Fact::Unknown,
                    src_match: Fact::Met,
                    dst_match: Fact::Met,
                }]
            ),
            Fact::Unknown
        );
        assert_eq!(
            file_bin_t(
                true,
                &[FileLinkTerm {
                    same_rel: true,
                    live: Fact::Unknown,
                    src_match: Fact::Unmet,
                    dst_match: Fact::Met,
                }]
            ),
            Fact::Unmet
        );

        assert_eq!(
            field_bin_t(ViewSlot::Unread, true, true, &[]),
            Fact::Unknown
        );
        assert_eq!(field_bin_t(ViewSlot::Read, false, false, &[]), Fact::Unmet);
        assert_eq!(
            un_t(ViewSlot::Unread, true, true, true, true),
            Fact::Unknown
        );
        assert_eq!(
            un_t(ViewSlot::Absent, false, true, false, false),
            Fact::Unknown
        );
        assert_eq!(
            un_t(ViewSlot::Absent, false, true, false, true),
            Fact::Unmet
        );
    }
}
