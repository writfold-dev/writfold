//! Picture lifecycle in a provider conversation (#1593, #1577):
//! wires `carry`, `shed`, `size`, `after`, `again`, and `resumed` over the
//! Responses adapter's conversation items.
mod adapter;
use crate::journal::picture::{PictureLeft, PictureSettled, SettledEnd};
use crate::pictures::{KEEP_AFTER_SHED, MAX_CARRIED, Pictures, Recovered};
#[cfg(test)]
pub(super) use adapter::request_body;
pub(super) use adapter::{build_request, settle_openai, take_request};
pub(crate) use adapter::{recover_pictures, set_pictures};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use writfold_core::native::picture::{
    Fault, For, Next, Pic, Sent, Standing, Takes, Why, after, again, carry, resumed, shed, size,
};
use writfold_harness::{
    id::{AgentId, CallId},
    tool::{Picture, TakenOut, picture::words_for},
};

/// One picture attached to an item in the adapter's conversation.
/// Never holds raw bytes: only metadata and its one-way `Standing`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HeldPic {
    pub call: CallId,
    pub meta: Picture,
    pub standing: Standing,
    pub refused_status: Option<u16>,
}

impl HeldPic {
    pub fn from_meta(call: CallId, meta: Picture) -> Self {
        HeldPic {
            call,
            meta,
            standing: Standing::Held,
            refused_status: None,
        }
    }
}

/// THE one inline image constructor on the Responses wire (wiring claim #9):
/// always an inline base64 data URI at a fixed level of detail, never a URL
/// and never a `file_id`.
pub fn inline_image(png_bytes: &[u8]) -> Value {
    let encoded = crate::auth::b64::encode_standard(png_bytes);
    json!({
        "type": "input_image",
        "image_url": format!("data:image/png;base64,{encoded}"),
        "detail": crate::pictures::IMAGE_DETAIL,
    })
}

/// Encode an item's text and pictures for a turn request on the Responses wire.
/// With no picture carried as bytes, returns a plain JSON string identical to
/// a picture-free session; with one or more carried as bytes, returns an array
/// of `input_text` followed by inline `input_image` parts.
pub fn encode_turn_content(
    text: &str,
    pics: &[HeldPic],
    takes: Takes,
    bytes_map: &BTreeMap<String, Vec<u8>>,
) -> Value {
    if pics.is_empty() {
        return Value::String(text.to_owned());
    }
    let mut combined = text.to_owned();
    let mut images = Vec::new();
    for pic in pics {
        match carry(For::Turn, takes, pic.standing) {
            Sent::Bytes => {
                if let Some(bytes) = bytes_map.get(&pic.meta.digest) {
                    images.push(inline_image(bytes));
                } else {
                    append_line(
                        &mut combined,
                        &words_for(Why::Missing, &pic.meta.path, None),
                    );
                }
            }
            Sent::Words(why) => {
                append_line(
                    &mut combined,
                    &words_for(why, &pic.meta.path, pic.refused_status),
                );
            }
        }
    }
    if images.is_empty() {
        return Value::String(combined);
    }
    let mut parts = Vec::with_capacity(1 + images.len());
    parts.push(json!({"type": "input_text", "text": combined}));
    parts.extend(images);
    Value::Array(parts)
}

/// Words representing an item's pictures in a cut summary request.
/// Always uses `carry(For::Summary, ...)` — never returns bytes.
pub fn summary_words(pics: &[HeldPic], takes: Takes) -> Vec<String> {
    pics.iter()
        .map(|pic| match carry(For::Summary, takes, pic.standing) {
            Sent::Bytes => words_for(Why::Summary, &pic.meta.path, None),
            Sent::Words(why) => words_for(why, &pic.meta.path, pic.refused_status),
        })
        .collect()
}

/// Item size in characters via `native::picture::size`: text length plus
/// `4 * image_tokens` for each held picture; left pictures weigh nothing.
pub fn item_size(text_len: usize, pics: &[HeldPic], image_tokens: u64) -> usize {
    if pics.is_empty() {
        return text_len;
    }
    let list: Vec<Pic> = pics
        .iter()
        .map(|pic| Pic {
            tokens: image_tokens,
            held: pic.standing == Standing::Held,
        })
        .collect();
    let total = size(u64::try_from(text_len).unwrap_or(u64::MAX), &list);
    usize::try_from(total).unwrap_or(usize::MAX)
}

fn append_line(out: &mut String, line: &str) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(line);
}

/// Transient per-request picture state built before sending and consumed when
/// the request finishes.
#[derive(Default)]
pub struct Prepared {
    /// Verified bytes keyed by digest, only for the duration of one request.
    pub bytes: BTreeMap<String, Vec<u8>>,
    /// Pictures carried as bytes in this request: `(call, digest, path)`.
    pub carried: Vec<(CallId, String, String)>,
    /// Request number if `picture_sent` was synced before this request.
    pub sent_req: Option<u64>,
    /// Model name used when building this request.
    pub model: String,
    /// Operator notices produced during preparation (missing bytes or room shed).
    pub notices: Vec<TakenOut>,
    /// Journal fsync error during `picture_left` or `picture_sent`; when set,
    /// the request MUST NOT be sent (`OneBlame` / `LeftIsDurable`).
    pub journal_error: Option<String>,
}

/// Prepare `agent`'s pictures right before building a turn request:
/// 1. Verify store bytes for every carried picture; missing/tampered -> `Why::Missing` + fsync `picture_left`.
/// 2. Call `native::picture::shed(8, 4, carried)`; oldest shed -> `Why::Room` + fsync `picture_left`.
/// 3. If any carried picture is unaccepted for `model`, fsync `picture_sent`.
/// 4. Clear `agent`'s fresh-picture door counter.
pub fn prepare(
    agent: AgentId,
    model: &str,
    takes: Takes,
    pics: &mut [&mut HeldPic],
    store: &Pictures,
) -> Prepared {
    let mut out = Prepared {
        model: model.to_owned(),
        ..Prepared::default()
    };
    let mut missing_paths = Vec::new();
    let mut live_indices = Vec::new();
    for (idx, pic) in pics.iter_mut().enumerate() {
        if carry(For::Turn, takes, pic.standing) != Sent::Bytes {
            continue;
        }
        match store.read_verified(&pic.meta.digest) {
            Some(bytes) => {
                out.bytes.entry(pic.meta.digest.clone()).or_insert(bytes);
                live_indices.push(idx);
            }
            None => {
                pic.standing = Standing::Left(Why::Missing);
                if let Err(why) = store.log_left(&PictureLeft {
                    agent,
                    call: pic.call,
                    digest: pic.meta.digest.clone(),
                    request: 0,
                    why: Why::Missing,
                    status: None,
                    model: None,
                }) {
                    out.journal_error.get_or_insert(why);
                }
                missing_paths.push(pic.meta.path.clone());
            }
        }
    }
    if !missing_paths.is_empty() {
        let count = missing_paths.len();
        out.notices.push(TakenOut {
            why: Why::Missing,
            status: None,
            paths: missing_paths,
            count,
            kept: 0,
            resent: false,
        });
    }
    let drop_n = shed(MAX_CARRIED, KEEP_AFTER_SHED, live_indices.len());
    adapter::shed_room(agent, drop_n, &live_indices, pics, store, &mut out);
    adapter::record_carried_and_sent(agent, model, &live_indices[drop_n..], pics, store, &mut out);
    store.clear_fresh(agent);
    out
}

/// Settle a request that completed cleanly: append `picture_settled(answered)`
/// and mark all carried digests accepted for `prepared.model`.
pub fn settle_answered(agent: AgentId, prepared: &Prepared, store: &Pictures) {
    if let Some(req) = prepared.sent_req {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "picture_settled is a non-fsynced close line; failure on close is conservative on resume"
        )]
        let _ = store.log_settled(&PictureSettled {
            agent,
            request: req,
            end: SettledEnd::Answered,
        });
    }
    if !prepared.carried.is_empty() {
        let digests: Vec<String> = prepared.carried.iter().map(|(_, d, _)| d.clone()).collect();
        store.mark_accepted(&digests, &prepared.model);
    }
}

/// Settle a failed or stopped request using `native::picture::after` and
/// `native::picture::again`, syncing `picture_left` before returning.
pub fn settle_failed(
    agent: AgentId,
    prepared: &Prepared,
    fault: Fault,
    status: Option<u16>,
    pics: &mut [&mut HeldPic],
    store: &Pictures,
) -> Option<TakenOut> {
    let req = prepared.sent_req.unwrap_or(0);
    let mut left_paths = Vec::new();
    let mut blamed_digests = BTreeSet::new();
    let mut left_count = 0usize;
    let mut left_synced = true;
    let why = match fault {
        Fault::Refused => Why::Refused,
        _ => Why::Failed,
    };
    for (call, digest, path) in &prepared.carried {
        let accepted = store.is_accepted(digest, &prepared.model);
        if after(accepted, fault) == Next::Leave
            && let Some(pic) = pics.iter_mut().find(|p| {
                p.call == *call && p.meta.digest == *digest && p.standing == Standing::Held
            })
        {
            pic.standing = Standing::Left(why);
            pic.refused_status = status.filter(|_| fault == Fault::Refused);
            if store
                .log_left(&PictureLeft {
                    agent,
                    call: *call,
                    digest: digest.clone(),
                    request: req,
                    why,
                    status: pic.refused_status,
                    model: Some(prepared.model.clone()),
                })
                .is_err()
            {
                left_synced = false;
            }
            blamed_digests.insert(digest.clone());
            left_paths.push(path.clone());
            left_count = left_count.saturating_add(1);
        }
    }
    for digest in blamed_digests {
        store.record_failure(&digest, &prepared.model, req);
    }
    if let Some(sent_req) = prepared.sent_req {
        let end = match fault {
            Fault::Unsent => SettledEnd::Unsent,
            Fault::Unjudged => SettledEnd::Unjudged,
            Fault::Stopped => SettledEnd::Stopped,
            Fault::Refused => SettledEnd::Refused,
            Fault::Other => SettledEnd::Failed,
        };
        #[expect(
            clippy::let_underscore_must_use,
            reason = "picture_settled is a non-fsynced close line; picture_left was already synced"
        )]
        let _ = store.log_settled(&PictureSettled {
            agent,
            request: sent_req,
            end,
        });
    }
    let resent = left_synced && again(fault, left_count);
    (left_count > 0).then_some(TakenOut {
        why,
        status: status.filter(|_| fault == Fault::Refused),
        paths: left_paths,
        count: left_count,
        kept: 0,
        resent,
    })
}

/// Apply recovered journal lines and `native::picture::resumed` + store check
/// to every picture in `agent`'s recalled conversation on resume (#1593).
pub fn recover_agent(
    agent: AgentId,
    pics: &mut [&mut HeldPic],
    recovered: &Recovered,
    store: &Pictures,
) -> Vec<TakenOut> {
    let mut unknown_paths = Vec::new();
    let mut missing_paths = Vec::new();
    for pic in pics.iter_mut() {
        if let Some((why, status)) = recovered.left.get(&(pic.call, pic.meta.digest.clone())) {
            pic.standing = Standing::Left(*why);
            pic.refused_status = *status;
            continue;
        }
        let open = recovered.unsettled.get(&(agent, pic.meta.digest.clone()));
        let sent = open.is_some();
        let closed = !sent;
        let accepted = open.is_some_and(|(_, model)| store.is_accepted(&pic.meta.digest, model));
        if resumed(accepted, sent, closed) == Next::Leave {
            let (req, model) = open.cloned().unwrap_or((0, String::new()));
            pic.standing = Standing::Left(Why::Unknown);
            #[expect(
                clippy::let_underscore_must_use,
                reason = "recovery still marks standing Left(Unknown) even if the journal is read-only"
            )]
            let _ = store.log_left(&PictureLeft {
                agent,
                call: pic.call,
                digest: pic.meta.digest.clone(),
                request: req,
                why: Why::Unknown,
                status: None,
                model: (!model.is_empty()).then_some(model.clone()),
            });
            if !model.is_empty() {
                store.record_failure(&pic.meta.digest, &model, req);
            }
            unknown_paths.push(pic.meta.path.clone());
            continue;
        }
        if store.store_dir().is_some() && store.read_verified(&pic.meta.digest).is_none() {
            pic.standing = Standing::Left(Why::Missing);
            #[expect(
                clippy::let_underscore_must_use,
                reason = "recovery still marks standing Left(Missing) even if the journal is read-only"
            )]
            let _ = store.log_left(&PictureLeft {
                agent,
                call: pic.call,
                digest: pic.meta.digest.clone(),
                request: 0,
                why: Why::Missing,
                status: None,
                model: None,
            });
            missing_paths.push(pic.meta.path.clone());
        }
    }
    let mut notices = Vec::new();
    if !unknown_paths.is_empty() {
        let count = unknown_paths.len();
        notices.push(TakenOut {
            why: Why::Unknown,
            status: None,
            paths: unknown_paths,
            count,
            kept: 0,
            resent: false,
        });
    }
    if !missing_paths.is_empty() {
        let count = missing_paths.len();
        notices.push(TakenOut {
            why: Why::Missing,
            status: None,
            paths: missing_paths,
            count,
            kept: 0,
            resent: false,
        });
    }
    notices
}
