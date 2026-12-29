//! Surface read verbs (`brief`, `measured`, `policy`, `timeline`) that consult
//! runs, plans, gates, deliveries, guard rules, or reports above the pure `kb`
//! layer.
pub mod brief;
mod brief_runs;
pub mod index_hooks;
pub mod measured;
pub mod narrowed;
pub mod policy;
mod policy_defaults;
pub mod policy_open;
mod policy_open_read;
pub mod policy_paths;
mod policy_pin;
mod policy_would_owe;
pub mod timeline;
