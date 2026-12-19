//! Which credential a request uses, and whether it must be refreshed first:
//! a pure function of what is set, what is stored and the clock (RFC
//! 2026-12-19-harness-login). It reads no file and no variable.

/// How long before its expiry a refreshable credential is refreshed.
pub const SKEW: u64 = 300;

/// What the stored file holds, as far as the decision needs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stored {
    Nothing,
    /// A pasted key: it has no expiry.
    ApiKey,
    /// A ChatGPT sign-in: a minted key that lasts until `expires_at`
    /// (seconds since the epoch), renewable with a refresh token or not.
    Chatgpt {
        expires_at: u64,
        refreshable: bool,
    },
}

/// What the request does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pick {
    /// The environment's key; the file is not read.
    Env,
    /// The stored key as it is.
    Stored,
    /// Renew the stored credential, then use it.
    Refresh,
    /// There is nothing usable: the operator signs in.
    Nothing,
}

/// The decision. Laws (each enumerated in the tests):
/// - an environment key always wins;
/// - an expired credential is never used as it is;
/// - a refreshable ChatGPT credential within [`SKEW`] of its expiry is
///   refreshed;
/// - a stored API key is used at every time.
pub fn pick(env_key: bool, stored: Stored, now: u64) -> Pick {
    if env_key {
        return Pick::Env;
    }
    match stored {
        Stored::Nothing => Pick::Nothing,
        Stored::ApiKey => Pick::Stored,
        Stored::Chatgpt {
            expires_at,
            refreshable,
        } => {
            let expired = now >= expires_at;
            let near = now.saturating_add(SKEW) >= expires_at;
            match (refreshable, near, expired) {
                (true, true, _) => Pick::Refresh,
                (false, _, true) => Pick::Nothing,
                _ => Pick::Stored,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_stored() -> Vec<Stored> {
        let mut all = vec![Stored::Nothing, Stored::ApiKey];
        for expires_at in [0, 1, 299, 300, 301, 1000, 5000] {
            for refreshable in [false, true] {
                all.push(Stored::Chatgpt {
                    expires_at,
                    refreshable,
                });
            }
        }
        all
    }

    const CLOCKS: [u64; 8] = [0, 1, 299, 300, 700, 1000, 4999, 5000];

    #[test]
    fn the_environment_key_wins_over_whatever_is_stored() {
        for stored in every_stored() {
            for now in CLOCKS {
                assert_eq!(pick(true, stored, now), Pick::Env);
            }
        }
    }

    #[test]
    fn an_expired_credential_is_never_used_as_it_is() {
        for stored in every_stored() {
            for now in CLOCKS {
                if let Stored::Chatgpt { expires_at, .. } = stored
                    && now >= expires_at
                {
                    assert_ne!(pick(false, stored, now), Pick::Stored, "{stored:?} {now}");
                }
            }
        }
    }

    #[test]
    fn a_refreshable_credential_is_renewed_within_the_skew() {
        for now in CLOCKS {
            for expires_at in [0, 300, 301, 1000, 5000] {
                let stored = Stored::Chatgpt {
                    expires_at,
                    refreshable: true,
                };
                let near = now + SKEW >= expires_at;
                let want = if near { Pick::Refresh } else { Pick::Stored };
                assert_eq!(pick(false, stored, now), want, "{expires_at} {now}");
            }
        }
    }

    #[test]
    fn a_stored_key_has_no_expiry_and_nothing_stored_is_nothing() {
        for now in CLOCKS.iter().copied().chain([u64::MAX]) {
            assert_eq!(pick(false, Stored::ApiKey, now), Pick::Stored);
            assert_eq!(pick(false, Stored::Nothing, now), Pick::Nothing);
        }
    }

    #[test]
    fn an_unrefreshable_credential_is_used_until_it_expires_and_not_after() {
        let stored = Stored::Chatgpt {
            expires_at: 1000,
            refreshable: false,
        };
        assert_eq!(pick(false, stored, 999), Pick::Stored);
        assert_eq!(pick(false, stored, 1000), Pick::Nothing);
    }
}
