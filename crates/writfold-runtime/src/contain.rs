//! Containment for a command (#456): bubblewrap with every namespace
//! unshared, and a system-call filter ([`seccomp`], #649). It is the one
//! implementation behind the harness's `run` tool and a gate's command
//! under the agent's `kb` tool. What is allowed is the
//! caller's decision (the proved `native::run::gate_plan` and `admit`);
//! this module only builds the sandbox it asks for. Containment, not proof:
//! the kernel and bubblewrap are trusted, not checked.
pub mod gitdir;
mod library;
pub mod own;
pub mod sandbox;
pub mod seccomp;
pub mod sockets;

pub use library::{library_link, named_library};
pub use sandbox::{Folders, Spec, Tools, available, empty_worker, holds_home, resolve};
