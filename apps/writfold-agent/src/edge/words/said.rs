//! Message types for words under the prompt (`/` skills and `@` files,
//! #1686, #1796). Everything flows through the single queue with zero shared
//! mutexes.
use crate::edge::{Input, Keys};
use crate::queue::Queue;
use std::collections::BTreeSet;
use std::sync::Arc;
use writfold_harness_view::inert::Unseen;
use writfold_harness_view::list;
use writfold_harness_view::paths::{Found, Word};
use writfold_harness_view::words;

/// What flows for `/` and `@` words, names-thread results, and prompt
/// paste/draft diagnostics.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Said {
    /// The `@` word the list is for, each time it changes.
    Word(Option<Word>),
    /// A key that moves the focus of the `@` list.
    Move(list::Key),
    /// Enter or Tab on the `@` list: the owner resolves it synchronously when
    /// rows are ready, or holds arriving keys up to 200 ms while walking.
    Take(Word, u64),
    /// A typed name the walk has not reached.
    LookUp(String),
    /// Rows for the `@` list, from the names thread through the single queue.
    Rows(Found),
    /// Complete walked file set from the names thread through the single queue.
    Walked {
        files: Arc<BTreeSet<String>>,
        complete: bool,
    },
    /// Point lookup answer from the names thread through the single queue.
    Looked { name: String, files: Vec<String> },
    /// What the prompt sent next brings with it.
    Brought {
        paths: Vec<String>,
        unlooked: Vec<String>,
        places: Vec<(usize, usize)>,
        /// The skills to load, each once (#1669).
        skills: Vec<String>,
        /// Folded-on-arrival pasted blocks inside the prompt (#1466).
        blocks: Vec<writfold_harness::event::PasteBlock>,
    },
    /// A pick found no row in time while the tree is walked.
    Still,
    /// The row that was in focus is gone: nothing was taken.
    Lost,
    /// Enter was pressed for a box that is gone, over a draft.
    Doubled,
    /// `ctrl+g` was pressed when the box may not have been there.
    Late,
    /// A ninth path was asked for.
    Full,
    /// A paste of so many bytes did not fit in the prompt.
    TooLong(usize),
    /// A paste held a NUL: it is not text, and none of it went in.
    NotText,
    /// A paste went in with so many characters that are drawn as text.
    Unseen(Unseen),
    /// A paste folded: its lines and characters.
    Folded((usize, usize)),
    /// A key deleted the folded paste of this number.
    Removed(usize),
    /// A paste matched a secret pattern: `(optional paste number, 1-based line)` (#1468).
    Secret { number: Option<usize>, line: usize },
    /// Enter on a draft of so many bytes, more than a prompt holds.
    Over(usize),
    /// Where the draft names its picked paths, each time that changes.
    Marks(Vec<(usize, usize)>),
    /// Where the draft's command, named skills, and paths are (#1669, #1686).
    Acts(Vec<(usize, usize)>),
    /// Enter or Tab on a skill that cannot be loaded, and why.
    Off(String),
    /// The list of skills under the word at the cursor.
    Skills(Option<words::Listing>),
}

/// The owner's answer to a file pick.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Answer {
    /// The path of the row in focus.
    Row(String),
    /// The walk has ended, and nothing holds the letters.
    Nothing,
    /// The row that was in focus is gone, and no other has it.
    Lost,
    /// The walk has not ended and there is no row yet (#1703).
    Listing,
}

impl Keys {
    /// A way for another thread to put an input before the owner.
    pub fn sender(&self) -> Queue<Input> {
        self.0.clone()
    }
}
