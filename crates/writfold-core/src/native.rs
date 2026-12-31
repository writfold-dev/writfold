//! Native harness decision kernels (#452). Each module holds pure,
//! IO-free decisions proved in Lean (`proofs/Calculus/`, `proofs/Writfold/`).

pub mod absent;
pub mod approval;
pub mod asked;
pub mod attempt;
pub mod authority;
pub mod batch;
pub mod budget;
pub mod change;
pub mod commit;
pub mod compact;
pub mod fleet;
pub mod goal;
pub mod policy;
pub mod read;
pub mod turn;
pub mod verdict;
// Effect kernels (#455, #456, #468, #478).
pub mod grants;
pub mod instructions;
pub mod mail;
pub mod mode;
pub mod model;
pub mod names;
pub mod picture;
pub mod provider;
pub mod receipt;
pub mod relay;
pub mod report;
pub mod retry;
pub mod run;
pub mod session;
pub mod splice;
pub mod stopped;
pub mod task;
pub mod tool_root;
pub mod update;
pub mod wait;
pub mod web;
pub mod withhold;
