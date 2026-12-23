//! Codex's two answers as what the screen is told (#1114). Its interface may
//! change without notice, so every field is optional: one that is missing or
//! of another type removes the part it would have filled and nothing else.
use serde_json::Value;
use writfold_harness::event::{Resets, Window};
use writfold_harness_view::usage::asked::{Account, Asked, Credits, Saved};

/// A text field that says something.
fn text(value: &Value) -> Option<String> {
    let said = value.as_str()?.trim();
    (!said.is_empty()).then(|| said.to_owned())
}

/// The plan's name; Codex's `unknown` is no name.
fn plan(value: &Value) -> Option<String> {
    text(value).filter(|name| name != "unknown")
}

/// One window of a limit: none when nothing of it was stated.
fn window(name: &str, value: &Value) -> Option<Window> {
    let used = value["usedPercent"].as_u64().map(|percent| {
        u32::try_from(percent)
            .unwrap_or(u32::MAX)
            .saturating_mul(100)
    });
    let length = (value["windowDurationMins"].as_u64()).map(|minutes| minutes.saturating_mul(60));
    let resets = value["resetsAt"].as_u64().map(Resets::At);
    (used.is_some() || length.is_some() || resets.is_some()).then(|| Window {
        name: name.to_owned(),
        length,
        used,
        left: None,
        resets,
    })
}

/// The windows of one limit, the primary one first.
fn windows(limit: &Value) -> impl Iterator<Item = Window> {
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|name| window(name, &limit[name]))
}

fn saved(value: &Value) -> Option<Saved> {
    let count = value["availableCount"]
        .as_u64()
        .filter(|count| *count > 0)?;
    let first_expires = (value["credits"].as_array().into_iter().flatten())
        .filter(|one| one["status"] == "available")
        .filter_map(|one| one["expiresAt"].as_u64())
        .min();
    Some(Saved {
        count,
        first_expires,
    })
}

fn credits(value: &Value) -> Option<Credits> {
    if value["unlimited"].as_bool() == Some(true) {
        return Some(Credits::Unlimited);
    }
    let has = value["hasCredits"].as_bool() == Some(true);
    text(&value["balance"])
        .filter(|_| has)
        .map(Credits::Balance)
}

/// The further limits of `rateLimitsByLimitId`, without the main one.
fn more(limits: &Value) -> Vec<(String, Window)> {
    let main = text(&limits["rateLimits"]["limitId"]).unwrap_or_else(|| "codex".to_owned());
    let by_id = limits["rateLimitsByLimitId"].as_object();
    (by_id.into_iter().flatten())
        .filter(|(id, _)| **id != main)
        .flat_map(|(id, limit)| {
            let name = text(&limit["limitName"]).unwrap_or_else(|| id.clone());
            windows(limit).map(move |window| (name.clone(), window))
        })
        .collect()
}

/// The results of `account/read` and `account/rateLimits/read`.
pub fn read(account: &Value, limits: &Value) -> Asked {
    let main = &limits["rateLimits"];
    let account = &account["account"];
    Asked {
        plan: plan(&main["planType"]).or_else(|| plan(&account["planType"])),
        account: text(&account["email"]).map(Account),
        windows: windows(main).collect(),
        more: more(limits),
        saved: saved(&limits["rateLimitResetCredits"]),
        credits: credits(&main["credits"]),
    }
}

#[cfg(test)]
mod tests;
