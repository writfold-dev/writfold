//! Background remaining-quota cache for signed-in providers (#1124, #1126).
//! Respects `[usage] ask = false` and a 5-minute cooldown for status bar
//! polling; refreshed immediately on `/usage`, `/model`, and `r`.
use super::quota::{self, QuotaOutcome};
use crate::auth::Source;
use crate::providers::{PROVIDERS, Provider, key::Held};
use crate::wake::Bell;
use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicU64, Ordering},
};
use writfold_harness_view::usage::{self, Standing};

/// Minimum interval between background status-bar polls (5 minutes).
const AGAIN_S: u64 = 300;

/// Cached quota state for one provider.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub at: u64,
    pub asking: bool,
    pub outcome: Option<QuotaOutcome>,
}

/// Shared background remaining-quota cache across all signed-in providers.
#[derive(Clone, Default)]
pub struct Quotas {
    source: Option<Source>,
    ask_enabled: bool,
    inner: Arc<Mutex<BTreeMap<String, Entry>>>,
    answers: Arc<AtomicU64>,
    pub wake: Bell,
}

impl Quotas {
    pub fn new(source: Source, ask_enabled: bool, wake: Bell) -> Self {
        Quotas {
            source: Some(source),
            ask_enabled,
            inner: Arc::new(Mutex::new(BTreeMap::new())),
            answers: Arc::new(AtomicU64::new(0)),
            wake,
        }
    }

    pub fn ask_enabled(&self) -> bool {
        self.ask_enabled
    }

    pub fn source(&self) -> Option<&Source> {
        self.source.as_ref()
    }

    pub fn answers(&self) -> u64 {
        self.answers.load(Ordering::Relaxed)
    }

    pub fn entry(&self, provider_id: &str) -> Option<Entry> {
        let guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.get(provider_id).cloned()
    }

    #[cfg(test)]
    pub fn set_entry(&self, provider_id: &str, entry: Entry) {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.insert(provider_id.to_owned(), entry);
    }

    /// Tightest remaining window for `provider_id` from the last cached answer.
    pub fn standing(&self, provider_id: &str, now: u64, zone: i64) -> Option<Standing> {
        let entry = self.entry(provider_id)?;
        let QuotaOutcome::Stated { windows, .. } = entry.outcome? else {
            return None;
        };
        usage::standing(&windows, entry.at, now, zone)
    }

    /// Ask every signed-in provider with a quota endpoint (used on `/usage`, `/model`, and `r`).
    pub fn ask_all(&self) {
        if !self.ask_enabled {
            return;
        }
        let Some(source) = self.source.as_ref() else {
            return;
        };
        for row in PROVIDERS {
            let target = source.of(*row);
            if target.signed_out() {
                continue;
            }
            let base = target.base();
            let plan_key = target.is_plan_key();
            if quota::endpoint_url(row, &base, plan_key).is_some() {
                self.ask_provider(*row, false);
            }
        }
    }

    /// Poll `provider_id` for the status line if the 5-minute cooldown has elapsed.
    pub fn ask_again(&self, provider_id: &str) {
        if !self.ask_enabled {
            return;
        }
        let Some(row) = crate::providers::by_id(provider_id) else {
            return;
        };
        self.ask_provider(row, true);
    }

    fn ask_provider(&self, row: Provider, cooldown: bool) {
        let Some(source) = self.source.as_ref() else {
            return;
        };
        let target = source.of(row);
        if target.signed_out() {
            return;
        }
        let base = target.base();
        let plan_key = target.is_plan_key();
        if quota::endpoint_url(&row, &base, plan_key).is_none() {
            return;
        }
        let now = crate::auth::now();
        {
            let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let entry = guard.entry(row.id.to_owned()).or_default();
            if entry.asking {
                return;
            }
            if cooldown && entry.at > 0 && now.saturating_sub(entry.at) < AGAIN_S {
                return;
            }
            entry.asking = true;
        }
        let inner = Arc::clone(&self.inner);
        let answers = Arc::clone(&self.answers);
        let wake = self.wake.clone();
        crate::runtime::spawn_blocking(move || {
            let outcome = match target.resolve() {
                Ok(secret) => {
                    let held = Held::of(&row, secret, false, Some(&base));
                    quota::fetch(&row, &held, &base, plan_key, true)
                }
                Err(why) => QuotaOutcome::Unavailable {
                    why,
                    page: row.usage_page.to_owned(),
                },
            };
            let at = crate::auth::now();
            {
                let mut guard = inner.lock().unwrap_or_else(PoisonError::into_inner);
                guard.insert(
                    row.id.to_owned(),
                    Entry {
                        at,
                        asking: false,
                        outcome: Some(outcome),
                    },
                );
            }
            answers.fetch_add(1, Ordering::Relaxed);
            wake.wake();
        });
    }
}
