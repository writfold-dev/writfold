//! Native effects. Successful effects are constructed only after observed IO.
#![forbid(unsafe_code)]

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("writfold-runtime supports Linux/WSL x86_64 only");

pub mod contain;
pub mod fs;
pub mod git;
pub mod gitconfig;
mod own_home;
pub mod process;
pub mod testdir;
pub mod threads;
