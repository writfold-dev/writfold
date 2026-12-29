//! Dedicated non-blocking advisory lock `<git dir>/writfold/sync.lock` (#1778).
use crate::error::Result;
use std::fs::{File, OpenOptions};
use std::path::Path;

pub struct SyncLock {
    file: File,
}

impl SyncLock {
    /// Try to acquire `<state>/sync.lock` without blocking. Returns `Ok(None)`
    /// when another sync already holds it.
    pub fn try_acquire(state: &Path) -> Result<Option<Self>> {
        std::fs::create_dir_all(state)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(state.join("sync.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { file })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(error)) => Err(error.into()),
        }
    }
}

impl Drop for SyncLock {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "Drop cannot fail; close releases the lock"
        )]
        let _ = self.file.unlock();
    }
}
