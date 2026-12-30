//! URL keys, re-exported from [`writfold_sources::url`] so Core and the
//! fetch path share one pure URL normaliser without bringing HTTP into Core.
pub use writfold_sources::url::{has_userinfo, join, key, origin, parse_origin};
