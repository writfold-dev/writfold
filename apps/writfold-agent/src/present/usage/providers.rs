//! Per-provider "What is left" blocks for `/usage` (#1126).
use super::refused;
use crate::auth::OPENAI;
use crate::present::Present;
use writfold_harness_view::{line::Tone, scene::Scene, usage};

/// Per-provider "What is left" blocks for `/usage` (#1126): session's
/// provider first, then every other signed-in provider in table order.
pub(super) fn provider_blocks(
    present: &Present,
    scene: &Scene,
    session_prov: &str,
) -> Vec<usage::ProviderLeft> {
    let Some(source) = present.providers.quotas.source() else {
        return Vec::new();
    };
    let mut signed: Vec<crate::providers::Provider> = crate::providers::PROVIDERS
        .iter()
        .copied()
        .filter(|row| !source.of(*row).signed_out())
        .collect();
    if signed.len() <= 1 && session_prov == OPENAI.id {
        return Vec::new();
    }
    if let Some(pos) = signed.iter().position(|row| row.id == session_prov) {
        let first = signed.remove(pos);
        signed.insert(0, first);
    }
    let zone = present.usage.as_ref().map_or(0, |open| open.zone);
    signed
        .into_iter()
        .map(|row| provider_block(present, scene, source, row, zone))
        .collect()
}

fn provider_block(
    present: &Present,
    scene: &Scene,
    source: &crate::auth::Source,
    row: crate::providers::Provider,
    zone: i64,
) -> usage::ProviderLeft {
    if row.id == OPENAI.id {
        return openai_block(present, scene, source, row, zone);
    }
    other_provider_block(present, source, row, zone)
}

fn openai_block(
    present: &Present,
    scene: &Scene,
    source: &crate::auth::Source,
    row: crate::providers::Provider,
    zone: i64,
) -> usage::ProviderLeft {
    let target = source.of(row);
    if target.plan() {
        return openai_plan_block(present, scene, row, zone);
    }
    let page = crate::provider::key_page().unwrap_or(row.usage_page);
    if let Some((_, _, stated)) = &scene.limits
        && !stated.windows.is_empty()
    {
        let when = crate::login::card::when(stated.at, zone);
        return usage::ProviderLeft {
            name: row.name.to_owned(),
            sign_in: "API key".to_owned(),
            source: Some(format!("from response headers · {when}")),
            short_source: Some(format!("headers · {when}")),
            windows: stated.windows.clone(),
            at: stated.at,
            ..usage::ProviderLeft::default()
        };
    }
    usage::ProviderLeft {
        name: row.name.to_owned(),
        sign_in: "API key".to_owned(),
        empty: vec![(
            Tone::Dim,
            format!("API key; remaining quota is not stated · {page}"),
        )],
        ..usage::ProviderLeft::default()
    }
}

fn openai_plan_block(
    present: &Present,
    scene: &Scene,
    row: crate::providers::Provider,
    zone: i64,
) -> usage::ProviderLeft {
    if let Some((at, said)) = present.providers.codex.stated() {
        let when = crate::login::card::when(at, zone);
        return usage::ProviderLeft {
            name: row.name.to_owned(),
            sign_in: "Using ChatGPT plan".to_owned(),
            plan: said.plan,
            source: Some(format!("as Codex answered · {when} (undocumented)")),
            short_source: Some(format!("Codex · {when}")),
            windows: said.windows,
            at,
            more: said.more,
            saved: said.saved,
            credits: said.credits,
            note: present
                .providers
                .codex
                .asking()
                .then(|| (Tone::Dim, "asking Codex…".to_owned())),
            empty: Vec::new(),
            refused: refused(scene),
        };
    }
    let msg = present
        .providers
        .codex
        .kept()
        .and_then(|kept| match kept.answer {
            usage::asked::Answer::Stated(_) => None,
            usage::asked::Answer::NotInstalled => Some("Codex CLI is not installed".to_owned()),
            usage::asked::Answer::Inside => {
                Some("Codex CLI inside this repo is not run".to_owned())
            }
            usage::asked::Answer::SignedOut => Some("Codex CLI is not signed in".to_owned()),
            usage::asked::Answer::Silent { why, .. } => Some(why),
        })
        .or_else(|| {
            (!present.providers.codex.on())
                .then(|| "asking is turned off ([usage] ask = false)".to_owned())
        })
        .unwrap_or_else(|| "not stated".to_owned());
    usage::ProviderLeft {
        name: row.name.to_owned(),
        sign_in: "Using ChatGPT plan".to_owned(),
        empty: vec![(Tone::Dim, format!("{msg} · {}", row.usage_page))],
        refused: refused(scene),
        ..usage::ProviderLeft::default()
    }
}

fn other_provider_block(
    present: &Present,
    source: &crate::auth::Source,
    row: crate::providers::Provider,
    zone: i64,
) -> usage::ProviderLeft {
    let target = source.of(row);
    let base = target.base();
    let plan_key = target.is_plan_key();
    let sign_in = if plan_key {
        row.sign_ins
            .iter()
            .find(|w| w.plan_key)
            .map_or("plan", |w| w.name)
            .to_owned()
    } else {
        "API key".to_owned()
    };
    if crate::usage::quota::endpoint_url(&row, &base, plan_key).is_none() {
        return empty_block(
            row.name,
            sign_in,
            format!("does not publish remaining quota · {}", row.usage_page),
        );
    }
    if !present.providers.quotas.ask_enabled() {
        return empty_block(
            row.name,
            sign_in,
            format!(
                "asking is turned off ([usage] ask = false) · {}",
                row.usage_page
            ),
        );
    }
    match present.providers.quotas.entry(row.id) {
        Some(entry) => quota_entry_block(row, sign_in, entry, zone),
        None => empty_block(
            row.name,
            sign_in,
            format!("not asked yet · press r to check · {}", row.usage_page),
        ),
    }
}

fn empty_block(name: &str, sign_in: String, msg: String) -> usage::ProviderLeft {
    usage::ProviderLeft {
        name: name.to_owned(),
        sign_in,
        empty: vec![(Tone::Dim, msg)],
        ..usage::ProviderLeft::default()
    }
}

fn quota_entry_block(
    row: crate::providers::Provider,
    sign_in: String,
    entry: crate::usage::quotas::Entry,
    zone: i64,
) -> usage::ProviderLeft {
    match entry.outcome {
        Some(crate::usage::quota::QuotaOutcome::Stated {
            windows,
            source: src,
            undocumented,
        }) => {
            let when = crate::login::card::when(entry.at, zone);
            let suffix = if undocumented { " (undocumented)" } else { "" };
            usage::ProviderLeft {
                name: row.name.to_owned(),
                sign_in,
                source: Some(format!("{src} · {when}{suffix}")),
                short_source: Some(format!("{when}{suffix}")),
                windows,
                at: entry.at,
                note: entry
                    .asking
                    .then(|| (Tone::Dim, format!("asking {}…", row.name))),
                ..usage::ProviderLeft::default()
            }
        }
        Some(crate::usage::quota::QuotaOutcome::Unavailable { why, page }) => {
            empty_block(row.name, sign_in, format!("{why} · {page}"))
        }
        None => empty_block(
            row.name,
            sign_in,
            if entry.asking {
                format!("asking {}…", row.name)
            } else {
                format!("not stated · {}", row.usage_page)
            },
        ),
    }
}
