//! `kb.published` (#243) as a guard requirement: the proved fact
//! (`published_fact`, law U), with what is held here only.
use super::Owed;
use writfold_core::guard::Fact;

/// The requirement's fact and its text.
pub(super) fn owed(found: Option<&crate::published::Publication>) -> Owed {
    use writfold_core::guard::require::Upstream;
    let Some(p) = found else {
        return Owed::of(Fact::Unknown, "cannot tell: the KB is not under Git".into());
    };
    let text = match p.upstream {
        Upstream::Unreadable => "cannot tell: the KB's branch or upstream could not be read".into(),
        Upstream::Absent => "the KB branch tracks no upstream; push it (git push -u)".into(),
        Upstream::Tracked => format!(
            "KB has {}; commit and push them (git push)",
            crate::published::held(p)
        ),
    };
    Owed::of(p.fact(), text)
}
