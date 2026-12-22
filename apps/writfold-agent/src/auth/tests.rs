//! The sign-in, against a fake issuer on this machine. Nothing here calls
//! the real one.
mod cli;
pub(crate) mod fake;
mod flows;
mod source;
mod store;

use std::path::{Path, PathBuf};

pub type TestResult = Result<(), String>;

/// A scratch directory that goes away when it is dropped.
pub struct Tmp(pub PathBuf);

impl Tmp {
    pub fn new(name: &str) -> Result<Self, String> {
        let dir = std::env::temp_dir().join(format!("writfold-auth-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(Tmp(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
