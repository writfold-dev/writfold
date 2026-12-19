//! A value with the scratch directory it works in: the directory goes when
//! the value does, also when a test panics.
use writfold_runtime::testdir::Dir;

pub struct Guarded<T> {
    pub inner: T,
    _dir: Dir,
}

impl<T> Guarded<T> {
    pub fn new(inner: T, dir: Dir) -> Self {
        Self { inner, _dir: dir }
    }
}

impl<T> std::ops::Deref for Guarded<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.inner
    }
}

impl<T> std::ops::DerefMut for Guarded<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.inner
    }
}
