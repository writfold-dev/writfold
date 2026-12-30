//! Pictures as content: pure decisions (#1576, `proofs/Calculus/Picture.lean`).
//!
//! What a picture may witness is not here: a look's coverage is `unknown`,
//! and `Calculus.Cover.unknown_never_saw` already says the rest.
//!
//! Five decisions:
//! 1. [`carry`]: whether a request holds a picture's bytes.
//! 2. [`admit`]: whether a file read becomes a stored picture.
//! 3. [`after`], [`again`]: what a failed request does to the pictures it
//!    carried, and whether the request is built again.
//! 4. [`resumed`]: what a resume does with a picture a request carried.
//! 5. [`shed`], [`size`]: what leaves for room, and what a picture weighs.

/// What a model's row says of images.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Takes {
    /// The row says the model takes images.
    Yes,
    /// The row says the model takes no images.
    No,
    /// The table has no row, or the row does not say.
    Unstated,
}

/// What a request is for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum For {
    /// A turn of the conversation.
    Turn,
    /// The summary a cut asks for.
    Summary,
}

/// Why words stand where a picture's bytes would.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Why {
    /// The model of this request takes none.
    Model,
    /// The request writes a summary: it carries words only.
    Summary,
    /// The provider refused, by status, a request that carried it.
    Refused,
    /// A request that carried it failed after it was sent, in another way.
    Failed,
    /// The session stopped while a request carried it: its end is not known.
    Unknown,
    /// It left so that the request fits.
    Room,
    /// The store no longer has its bytes.
    Missing,
}

/// Where a picture stands in a conversation. It only ever goes from `Held`
/// to `Left`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Standing {
    Held,
    Left(Why),
}

/// What one request holds for one picture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sent {
    Bytes,
    Words(Why),
}

/// A file's kind, from its first bytes and never from its name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Png,
    Other,
}

/// The limits for admitting a picture. Bytes are a file's own bytes, not
/// their base64 encoding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// One picture's bytes.
    pub bytes: u64,
    /// Its width and its height.
    pub side: u64,
    /// Width times height.
    pub pixels: u64,
    /// All the pictures one session stores.
    pub store: u64,
    /// The pictures one request may bring that no request has carried yet.
    pub fresh: usize,
    /// How often the same bytes may fail, for one model, in a request the
    /// provider judged or may have, before they are not taken again.
    pub bar: u32,
}

/// Why a picture within reach of a model is not taken.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    /// These bytes failed for this model as often as the bar.
    Barred,
    /// The file exceeds one picture's byte limit.
    Large,
    /// The header gave no width and height.
    Unread,
    /// A side or the total pixels exceed the limit.
    Wide,
    /// The next request already brings as many new pictures as it may.
    Crowded,
    /// The session's store is full.
    Full,
}

/// Outcome of deciding whether a file read becomes a stored picture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Admit {
    /// The bytes are stored and the result names them.
    Store,
    /// The model gets the path and what the file is. Nothing is stored.
    PathOnly,
    /// Refused, with the step that would make it fit. Nothing is stored.
    Refuse(Refused),
}

/// How a request ended, when it did not end in a response.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    /// The connection never opened: nothing was sent.
    Unsent,
    /// A status that does not judge the request (401, 403, 429).
    Unjudged,
    /// The person stopped the turn.
    Stopped,
    /// A status that refuses the request itself (400, 413, 415, 422).
    Refused,
    /// Anything else that is final: the provider may have judged it.
    Other,
}

/// What happens to a picture after a failed request or at a resume.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Next {
    Stay,
    Leave,
}

/// One picture of a conversation: its stated weight in tokens, and whether
/// it is held.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pic {
    pub tokens: u64,
    pub held: bool,
}

/// Whether one request holds a picture's bytes or words. Every case is
/// written out over its types.
pub fn carry(for_what: For, takes: Takes, standing: Standing) -> Sent {
    match (for_what, takes, standing) {
        (For::Turn, Takes::Yes, Standing::Held) => Sent::Bytes,
        (For::Turn, Takes::Yes, Standing::Left(why)) => Sent::Words(why),
        (For::Turn, Takes::No, Standing::Held) => Sent::Words(Why::Model),
        (For::Turn, Takes::No, Standing::Left(why)) => Sent::Words(why),
        (For::Turn, Takes::Unstated, Standing::Held) => Sent::Words(Why::Model),
        (For::Turn, Takes::Unstated, Standing::Left(why)) => Sent::Words(why),
        (For::Summary, Takes::Yes, Standing::Held) => Sent::Words(Why::Summary),
        (For::Summary, Takes::Yes, Standing::Left(why)) => Sent::Words(why),
        (For::Summary, Takes::No, Standing::Held) => Sent::Words(Why::Summary),
        (For::Summary, Takes::No, Standing::Left(why)) => Sent::Words(why),
        (For::Summary, Takes::Unstated, Standing::Held) => Sent::Words(Why::Summary),
        (For::Summary, Takes::Unstated, Standing::Left(why)) => Sent::Words(why),
    }
}

/// Whether a file read becomes a stored picture.
///
/// `dims`: what the header reader gave. `stored`: the bytes this session
/// has stored and reserved. `fresh`: this agent's pictures that no request
/// has carried yet. `failures`: how often durable lines say these bytes
/// left, for this model, after a request the provider judged or may have,
/// counted by request.
#[expect(
    clippy::too_many_arguments,
    reason = "matches the Calculus.Picture.admit signature directly"
)]
pub fn admit(
    limits: Limits,
    takes: Takes,
    kind: Kind,
    bytes: u64,
    dims: Option<(u64, u64)>,
    stored: u64,
    fresh: usize,
    failures: u32,
) -> Admit {
    match takes {
        Takes::Yes => {}
        Takes::No | Takes::Unstated => return Admit::PathOnly,
    }
    match kind {
        Kind::Png => {}
        Kind::Other => return Admit::PathOnly,
    }
    if failures >= limits.bar {
        return Admit::Refuse(Refused::Barred);
    }
    if bytes > limits.bytes {
        return Admit::Refuse(Refused::Large);
    }
    let (width, height) = match dims {
        None => return Admit::Refuse(Refused::Unread),
        Some((w, h)) => (w, h),
    };
    if width == 0 || height == 0 {
        return Admit::Refuse(Refused::Unread);
    }
    if width > limits.side || height > limits.side || width > limits.pixels / height {
        return Admit::Refuse(Refused::Wide);
    }
    if fresh >= limits.fresh {
        return Admit::Refuse(Refused::Crowded);
    }
    if stored > limits.store || bytes > limits.store - stored {
        return Admit::Refuse(Refused::Full);
    }
    Admit::Store
}

/// What a failed request does to one picture it carried.
/// `accepted`: some completed response answered a request that carried
/// these bytes to this model.
pub fn after(accepted: bool, fault: Fault) -> Next {
    if accepted {
        return Next::Stay;
    }
    match fault {
        Fault::Unsent => Next::Stay,
        Fault::Unjudged => Next::Stay,
        Fault::Stopped => Next::Stay,
        Fault::Refused => Next::Leave,
        Fault::Other => Next::Leave,
    }
}

/// Whether the request is built again and sent once more.
/// `left`: how many pictures this failure made leave.
pub fn again(fault: Fault, left: usize) -> bool {
    match fault {
        Fault::Unsent => false,
        Fault::Unjudged => false,
        Fault::Stopped => false,
        Fault::Refused => left > 0,
        Fault::Other => false,
    }
}

/// What a resume does with a picture a request carried whose end the
/// journal may not tell.
pub fn resumed(accepted: bool, sent: bool, closed: bool) -> Next {
    if accepted {
        Next::Stay
    } else if sent && !closed {
        Next::Leave
    } else {
        Next::Stay
    }
}

/// How many of the oldest pictures a request would carry leave before it:
/// none while they are at most `most`; else all but the newest `few`, so
/// that the next ones find room.
#[expect(
    clippy::implicit_saturating_sub,
    reason = "the extraction proves this subtraction guarded by the comparison"
)]
pub fn shed(most: usize, few: usize, carried: usize) -> usize {
    if carried <= most {
        0
    } else if carried > few {
        carried - few
    } else {
        0
    }
}

/// The tokens of the held pictures, saturated at `u64::MAX`.
fn weight(pics: &[Pic]) -> u64 {
    let mut total: u64 = 0;
    let mut i: usize = 0;
    while i < pics.len() {
        if pics[i].held {
            let tokens = pics[i].tokens;
            if tokens > u64::MAX - total {
                total = u64::MAX;
            } else {
                total += tokens;
            }
        }
        i += 1;
    }
    total
}

/// An item's size in the unit a cut counts in (characters, four to a
/// token): its text and its held pictures, saturated at `u64::MAX`.
pub fn size(text: u64, pics: &[Pic]) -> u64 {
    let tokens = weight(pics);
    let pic_chars = if tokens > u64::MAX / 4 {
        u64::MAX
    } else {
        4 * tokens
    };
    if pic_chars > u64::MAX - text {
        u64::MAX
    } else {
        text + pic_chars
    }
}

#[cfg(test)]
mod tests;
