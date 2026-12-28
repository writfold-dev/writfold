//! Request type for `status --set closed --idle AGE` (#246); executed by
//! [`crate::govern::close_idle`].

/// The request.
#[derive(Clone, Debug)]
pub struct CloseIdle {
    pub age: String,
    pub project: Option<String>,
    pub note: String,
    pub dry_run: bool,
}
