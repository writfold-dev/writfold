//! `[compact] at` (#854).

/// When a cut of the context is due.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum At {
    /// So many tokens; zero is never.
    Tokens(u64),
    /// So many hundredths of the model's window.
    Share(u64),
}

impl At {
    pub(super) fn read(value: &str) -> Result<At, String> {
        let wrong = || "`at` is a share of the window (\"70%\") or a number of tokens".to_owned();
        let bare = value.trim().trim_matches('"');
        let share = bare.strip_suffix('%');
        let count: u64 = (share.unwrap_or(bare).trim().parse().ok()).ok_or_else(wrong)?;
        match share {
            None => Ok(At::Tokens(count)),
            Some(_) if (1..=95).contains(&count) => Ok(At::Share(count)),
            Some(_) => Err("a share is from 1% to 95%".to_owned()),
        }
    }
}
