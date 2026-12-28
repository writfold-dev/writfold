//! Observed KB pin and dirty-file snapshot: pure data shared by
//! [`crate::workspace`] and [`crate::index`].

/// The observed snapshot: HEAD (if any), the number of dirty KB inputs, and
/// a digest binding both (the index pin and the cursor binding).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pin {
    pub head: Option<String>,
    pub dirty: usize,
    pub digest: String,
}

impl Pin {
    /// `<commit12>[+dirty:<n>]`, or `none` outside Git or before a commit.
    pub fn label(&self) -> String {
        match &self.head {
            None => "none".into(),
            Some(head) if self.dirty == 0 => head.chars().take(12).collect(),
            Some(head) => format!("{}+dirty:{}", &head[..head.len().min(12)], self.dirty),
        }
    }
}

/// A pin and the dirty KB inputs it covers, as `(path, content digest)`
/// sorted by path.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub pin: Pin,
    pub dirty: Vec<(String, String)>,
}
