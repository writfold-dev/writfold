//! Which project `brief` (and session start) calls home when none is named
//! (#328, law R). The caller finds the candidates; this module only decides.
//!
//! Strongest first: the project directory of the KB the working directory
//! is in; else the projects of the assets whose locator is the enclosing
//! repository's URL, which must be exactly one; else, when the working
//! directory is inside the KB (a repository that is its own KB), the KB
//! itself, answered as a KB-wide brief. A stronger source that names
//! anything decides alone: two asset projects are ambiguous, never the KB.
//!
//! [`home`] is translated and proved (`proofs/Writfold/Home.lean`).

/// Where the home comes from.
pub enum Home {
    /// The project directory the working directory is in.
    Directory,
    /// The one project of the assets whose locator is this repository.
    Asset,
    /// The KB itself: the working directory is inside it, in no project.
    Kb,
    /// Two or more asset projects: no home.
    Ambiguous,
    /// None: the working directory names nothing.
    Nothing,
}

/// `directory`: the working directory is under a top-level directory of
/// the KB that is a project. `assets`: how many distinct projects the
/// assets whose locator matches the enclosing repository's URL name.
/// `inside`: the working directory is inside the KB's root.
pub fn home(directory: bool, assets: usize, inside: bool) -> Home {
    if directory {
        return Home::Directory;
    }
    if assets == 1 {
        return Home::Asset;
    }
    if assets > 1 {
        return Home::Ambiguous;
    }
    if inside {
        return Home::Kb;
    }
    Home::Nothing
}

#[cfg(test)]
mod tests {
    use super::{Home, home};

    fn word(h: Home) -> &'static str {
        match h {
            Home::Directory => "directory",
            Home::Asset => "asset",
            Home::Kb => "kb",
            Home::Ambiguous => "ambiguous",
            Home::Nothing => "nothing",
        }
    }

    #[test]
    fn every_input_is_decided_by_the_table() {
        for directory in [false, true] {
            for assets in 0usize..4 {
                for inside in [false, true] {
                    let want = if directory {
                        "directory"
                    } else if assets == 1 {
                        "asset"
                    } else if assets > 1 {
                        "ambiguous"
                    } else if inside {
                        "kb"
                    } else {
                        "nothing"
                    };
                    assert_eq!(word(home(directory, assets, inside)), want);
                }
            }
        }
    }
}
