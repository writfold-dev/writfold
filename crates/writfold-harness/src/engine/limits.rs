//! What a spawn is given and allowed (#532).
use super::ROOT_FUEL;
use writfold_core::native::budget;

/// What each spawn is given and allowed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub root_fuel: u64,
    pub child_fuel: u64,
    pub live: u8,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            root_fuel: ROOT_FUEL,
            child_fuel: budget::DEFAULT_FUEL,
            live: budget::DEFAULT_LIVE,
        }
    }
}
