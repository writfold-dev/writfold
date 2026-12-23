//! The model a request names.

/// A model and how hard it is asked to think: what a request names.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ModelChoice {
    pub id: String,
    /// The provider's word for the effort; none sends no such field.
    pub effort: Option<String>,
}
