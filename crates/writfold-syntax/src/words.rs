//! The words of the vocabulary language, once, each list separated by
//! spaces. The printer of `writfold-kb`, the colouring here and the editor
//! files under `editors/` are held to these.

macro_rules! formula {
    () => {
        "all some no lone one disj and or not implies iff in"
    };
}
macro_rules! declaration {
    () => {
        "abstract kind extend is relation lifecycle rule"
    };
}
macro_rules! inside {
    () => {
        "via list of acyclic source target per at most starts state final never through reach from after the fact needs gate"
    };
}

/// The words of a formula: never a bare name.
pub const FORMULA: &str = formula!();
/// The words that open a declaration.
pub const DECLARATION: &str = declaration!();
/// The words inside a block or a type.
pub const INSIDE: &str = inside!();
/// Every word that stands where the grammar puts it.
pub const KEYWORDS: &str = concat!(formula!(), " ", declaration!(), " ", inside!());
/// The two values that are written bare.
pub const VALUES: &str = "true false";
/// The type words: no kind's name.
pub const TYPES: &str = "text int bool null any ref";

/// Whether `word` is one of `list`.
pub fn listed(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|one| one == word)
}
