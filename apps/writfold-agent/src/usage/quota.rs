//! Remaining-quota queries for providers with undocumented usage endpoints:
//! - Kimi Code (#1122): `GET {base}/usages` at the chosen host (`api.kimi.ai` or `api.kimi.com`)
//! - Z.ai GLM Coding Plan (#1123): `GET {origin}/api/monitor/usage/quota/limit`
//!   (ONLY for a plan key after accepting the notice; NEVER for pay-as-you-go!)
//!
//! Every request goes through [`Held::authorize`] (origin-pinned, TLS/loopback
//! only, `redirects(0)`, `User-Agent: writfold/<version>`). Every response
//! field is optional: an unreadable or absent field is omitted and never guessed.
use crate::login::LeftWindow;
use crate::providers::{Provider, key::Held};
use serde_json::Value;
use std::io::Read;
use std::time::Duration;
use url::Url;
use writfold_harness::event::{Resets, Window};

/// Maximum time to wait for a remaining-quota endpoint.
pub const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BODY: u64 = 1 << 20;

/// What a provider's remaining-quota query returned.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QuotaOutcome {
    /// Stated windows, with who said them and whether the endpoint is undocumented.
    Stated {
        windows: Vec<Window>,
        source: String,
        undocumented: bool,
    },
    /// The endpoint is not applicable (e.g. pay-as-you-go) or did not answer.
    Unavailable { why: String, page: String },
}

/// Build the quota endpoint URL for `provider` at `base` (returning `None`
/// when no quota query applies, e.g. OpenAI or Z.ai pay-as-you-go).
pub fn endpoint_url(provider: &Provider, base: &str, plan_key: bool) -> Option<String> {
    let trimmed = base.trim_end_matches('/');
    match provider.id {
        "kimi" => Some(format!("{trimmed}/usages")),
        "zai" if plan_key => {
            let parsed = Url::parse(trimmed).ok()?;
            let origin = parsed.origin().ascii_serialization();
            Some(format!("{origin}/api/monitor/usage/quota/limit"))
        }
        _ => None,
    }
}

/// Query remaining quota windows for `provider`. Returns `Unavailable` when
/// `ask_enabled` is false (`[usage] ask = false`), when no endpoint applies,
/// or when the response cannot be read.
pub fn fetch(
    provider: &Provider,
    held: &Held,
    base: &str,
    plan_key: bool,
    ask_enabled: bool,
) -> QuotaOutcome {
    let page = provider.usage_page.to_owned();
    if !ask_enabled {
        return QuotaOutcome::Unavailable {
            why: "asking is turned off ([usage] ask = false)".to_owned(),
            page,
        };
    }
    let Some(url) = endpoint_url(provider, base, plan_key) else {
        return QuotaOutcome::Unavailable {
            why: format!("{} does not publish what is left", provider.name),
            page,
        };
    };
    let agent = ureq::AgentBuilder::new()
        .user_agent(crate::AGENT)
        .timeout(TIMEOUT)
        .redirects(0)
        .build();
    let request = match held.authorize(agent.get(&url)) {
        Ok(req) => req,
        Err(why) => return QuotaOutcome::Unavailable { why, page },
    };
    let reply = match request.call() {
        Ok(resp) if resp.status() == 200 => resp,
        Ok(resp) => {
            return QuotaOutcome::Unavailable {
                why: format!("status {}", resp.status()),
                page,
            };
        }
        Err(ureq::Error::Status(code, _)) => {
            return QuotaOutcome::Unavailable {
                why: format!("status {code}"),
                page,
            };
        }
        Err(ureq::Error::Transport(_)) => {
            return QuotaOutcome::Unavailable {
                why: "no answer".to_owned(),
                page,
            };
        }
    };
    let mut text = String::new();
    if reply
        .into_reader()
        .take(MAX_BODY)
        .read_to_string(&mut text)
        .is_err()
    {
        return QuotaOutcome::Unavailable {
            why: "the answer could not be read".to_owned(),
            page,
        };
    }
    let Ok(body) = serde_json::from_str::<Value>(&text) else {
        return QuotaOutcome::Unavailable {
            why: "the answer is not JSON".to_owned(),
            page,
        };
    };
    let windows = parse_windows(provider.id, &body);
    if windows.is_empty() {
        return QuotaOutcome::Unavailable {
            why: "no window was stated".to_owned(),
            page,
        };
    }
    QuotaOutcome::Stated {
        windows,
        source: format!("as {} answered", provider.name),
        undocumented: true,
    }
}

/// Convert stated [`Window`]s into `/login` post-check [`LeftWindow`] rows.
pub fn to_login_windows(windows: &[Window], zone: i64) -> Vec<LeftWindow> {
    windows
        .iter()
        .filter_map(|w| {
            let left = window_left_percent(w)?;
            let resets = w.resets.as_ref().map(|r| format_reset(r, zone));
            Some(LeftWindow {
                label: w.name.clone(),
                left,
                resets,
            })
        })
        .collect()
}

/// Remaining percentage `0..=100` from a `Window`, only when stated.
pub fn window_left_percent(window: &Window) -> Option<u8> {
    if let Some(used) = window.used {
        let pct = used.div_euclid(100).min(100);
        return u8::try_from(100_u32.saturating_sub(pct)).ok();
    }
    let (rem, lim) = window.left?;
    if lim == 0 {
        return None;
    }
    let pct = rem.min(lim).saturating_mul(100).div_euclid(lim).min(100);
    u8::try_from(pct).ok()
}

fn format_reset(resets: &Resets, zone: i64) -> String {
    match resets {
        Resets::At(at) => crate::login::card::when(*at, zone),
        Resets::After(secs, words) => {
            if !words.is_empty() {
                words.clone()
            } else if *secs >= 3600 {
                format!("in {}h", secs.div_euclid(3600))
            } else {
                format!("in {}m", secs.div_euclid(60).max(1))
            }
        }
    }
}

/// Parse provider quota JSON into [`Window`]s. Every field is optional;
/// malformed or missing fields are skipped and never guessed.
pub fn parse_windows(provider_id: &str, body: &Value) -> Vec<Window> {
    match provider_id {
        "kimi" => parse_kimi(body),
        "zai" => parse_zai(body),
        _ => Vec::new(),
    }
}

fn parse_kimi(body: &Value) -> Vec<Window> {
    let mut out = Vec::new();
    if let Some(usage) = body.get("usage").filter(|v| v.is_object())
        && let Some(win) = parse_kimi_detail("month", None, usage)
    {
        out.push(win);
    }
    let limits = body
        .get("limits")
        .or_else(|| body.get("data").and_then(|d| d.get("limits")))
        .and_then(Value::as_array);
    if let Some(limits) = limits {
        for item in limits {
            let (name, length) = kimi_window_meta(item);
            let detail = item.get("detail").unwrap_or(item);
            if let Some(win) = parse_kimi_detail(&name, length, detail) {
                out.push(win);
            }
        }
    }
    out
}

fn kimi_window_meta(item: &Value) -> (String, Option<u64>) {
    if let Some(label) = item["name"]
        .as_str()
        .or_else(|| item["label"].as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return (label.trim().to_owned(), None);
    }
    let dur = item["window"]["duration"].as_u64();
    let unit = item["window"]["timeUnit"].as_str().unwrap_or("");
    match (dur, unit) {
        (Some(d), u) if u.contains("HOUR") => (
            if d == 1 {
                "1 hour".to_owned()
            } else {
                format!("{d} hours")
            },
            Some(d.saturating_mul(3600)),
        ),
        (Some(d), u) if u.contains("MINUTE") => (format!("{d} min"), Some(d.saturating_mul(60))),
        (Some(d), u) if u.contains("DAY") => (
            if d == 1 {
                "day".to_owned()
            } else {
                format!("{d} days")
            },
            Some(d.saturating_mul(86_400)),
        ),
        (Some(1), u) if u.contains("MONTH") => ("month".to_owned(), Some(30 * 86_400)),
        _ => ("window".to_owned(), None),
    }
}

fn parse_kimi_detail(name: &str, length: Option<u64>, obj: &Value) -> Option<Window> {
    let resets = parse_reset_field(obj);
    if let Some(used_pct) = extract_used_percent(obj) {
        return Some(Window {
            name: name.to_owned(),
            length,
            used: Some(used_pct),
            left: None,
            resets,
        });
    }
    let limit = num_u64(obj.get("limit"))?;
    if limit == 0 {
        return None;
    }
    let remaining = num_u64(obj.get("remaining")).or_else(|| {
        let used = num_u64(obj.get("used"))?;
        Some(limit.saturating_sub(used))
    })?;
    let used_ratio = limit
        .saturating_sub(remaining.min(limit))
        .saturating_mul(10_000)
        .div_euclid(limit);
    Some(Window {
        name: name.to_owned(),
        length,
        used: u32::try_from(used_ratio.min(10_000)).ok(),
        left: Some((remaining.min(limit), limit)),
        resets,
    })
}

fn parse_zai(body: &Value) -> Vec<Window> {
    let limits = body
        .get("data")
        .and_then(|d| d.get("limits"))
        .or_else(|| body.get("limits"))
        .and_then(Value::as_array);
    let Some(limits) = limits else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in limits {
        if let Some(win) = parse_zai_entry(item) {
            out.push(win);
        }
    }
    out
}

fn parse_zai_entry(item: &Value) -> Option<Window> {
    let kind = item["type"].as_str().unwrap_or("");
    let label = item["name"]
        .as_str()
        .or_else(|| item["label"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| zai_label(kind, item));
    let resets = parse_reset_field(item);
    if let Some(used_pct) = extract_used_percent(item) {
        return Some(Window {
            name: label,
            length: None,
            used: Some(used_pct),
            left: None,
            resets,
        });
    }
    let limit = num_u64(item.get("usage")).or_else(|| num_u64(item.get("limit")))?;
    if limit == 0 {
        return None;
    }
    let remaining = num_u64(item.get("remaining")).or_else(|| {
        let current = num_u64(item.get("currentValue")).or_else(|| num_u64(item.get("used")))?;
        Some(limit.saturating_sub(current))
    })?;
    let used_ratio = limit
        .saturating_sub(remaining.min(limit))
        .saturating_mul(10_000)
        .div_euclid(limit);
    Some(Window {
        name: label,
        length: None,
        used: u32::try_from(used_ratio.min(10_000)).ok(),
        left: Some((remaining.min(limit), limit)),
        resets,
    })
}

fn zai_label(kind: &str, item: &Value) -> String {
    let number = item["number"].as_u64();
    let unit = item["unit"].as_u64();
    match (kind, number, unit) {
        ("TOKENS_LIMIT", Some(5), Some(3)) => "5 hours".to_owned(),
        ("TOKENS_LIMIT", Some(n), _) => format!("{n} hours"),
        ("TIME_LIMIT", _, _) => "weekly".to_owned(),
        (_, Some(n), _) => format!("{n}h window"),
        _ => "plan".to_owned(),
    }
}

/// Extract used percentage in hundredths of a percent (`0..=10_000`).
fn extract_used_percent(obj: &Value) -> Option<u32> {
    if let Some(used) = num_f64(
        obj.get("usedPercent")
            .or_else(|| obj.get("percentage"))
            .or_else(|| obj.get("used_percent")),
    ) {
        let clamped = used.clamp(0.0, 100.0);
        return Some((clamped * 100.0).round() as u32);
    }
    if let Some(rem) = num_f64(
        obj.get("remainingPercent")
            .or_else(|| obj.get("leftPercent"))
            .or_else(|| obj.get("remaining_percent")),
    ) {
        let clamped = (100.0 - rem.clamp(0.0, 100.0)).clamp(0.0, 100.0);
        return Some((clamped * 100.0).round() as u32);
    }
    None
}

fn parse_reset_field(obj: &Value) -> Option<Resets> {
    for key in ["resetTime", "nextResetTime", "resetsAt", "reset_at"] {
        let Some(val) = obj.get(key) else {
            continue;
        };
        if let Some(n) = num_u64(Some(val)) {
            let secs = if n > 10_000_000_000 {
                n.div_euclid(1_000)
            } else {
                n
            };
            return Some(Resets::At(secs));
        }
        if let Some(s) = val.as_str()
            && let Some(secs) = crate::journal::time::parse_utc(s)
        {
            return Some(Resets::At(secs));
        }
    }
    num_u64(obj.get("resetIn").or_else(|| obj.get("reset_in")))
        .map(|secs| Resets::After(secs, String::new()))
}

fn num_u64(val: Option<&Value>) -> Option<u64> {
    let val = val?;
    val.as_u64()
        .or_else(|| val.as_str()?.trim().parse::<u64>().ok())
}

fn num_f64(val: Option<&Value>) -> Option<f64> {
    let val = val?;
    val.as_f64()
        .or_else(|| val.as_str()?.trim().parse::<f64>().ok())
}

#[cfg(test)]
mod tests;
