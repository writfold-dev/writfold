//! Several providers (#1118, `proofs/Calculus/Provider.lean`,
//! `docs/rfcs/2026-12-23-models-from-several-providers.md`). Nothing here is
//! wired yet. The host gives numbers to providers and to origins, and reads
//! the operator's list of allowed providers; these kernels decide.
//!
//! A number given to `attach` stands for an origin, not a host name: scheme,
//! host and port as the `url` crate normalises them, so a key for one port or
//! for `https` is not a key for another port or for `http`.
//!
//! Laws (each a theorem in `Calculus.Provider`, linked by `*_implements`):
//! - `key_goes_home`: a credential is attached exactly to a request for one
//!   of its own origins.
//! - `unknown_host_bare`, `others_host_bare`: an origin of no provider, or of
//!   another, gets none.
//! - `allowed_goes`, `outside_asks_or_refuses`: a request is sent only to the
//!   session's provider or an allowed one; any other is asked about, or
//!   refused where there is nobody to ask.
//! - `named_round_trip`, `bare_is_session`, `short_round_trip`: the name
//!   shown is read back as the provider and the id it was made from.
use alloc::vec::Vec;

/// Whether a request carries the credential.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Wear {
    Attach,
    Bare,
}

/// Whether a request may go to a provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Goes {
    Send,
    Ask,
    Refuse,
}

/// A model's name read: the provider's place in the table, and the id.
#[derive(Debug, Eq, PartialEq)]
pub struct Named {
    pub provider: usize,
    pub id: Vec<u8>,
}

/// Whether `list` holds `wanted`.
pub fn holds(list: &[u64], wanted: u64) -> bool {
    let mut index = 0;
    while index < list.len() {
        if list[index] == wanted {
            return true;
        }
        index += 1;
    }
    false
}

/// `own` is every origin the credential may be sent to, `host` the request's.
pub fn attach(own: &[u64], host: u64) -> Wear {
    if holds(own, host) {
        Wear::Attach
    } else {
        Wear::Bare
    }
}

/// `operator`: whether there is somebody to ask.
pub fn goes(to: u64, session: u64, allowed: &[u64], operator: bool) -> Goes {
    if to == session || holds(allowed, to) {
        Goes::Send
    } else if operator {
        Goes::Ask
    } else {
        Goes::Refuse
    }
}

/// Where the first `/` of `text` is, or its length.
pub fn slash(text: &[u8]) -> usize {
    let mut index = 0;
    while index < text.len() {
        if text[index] == b'/' {
            return index;
        }
        index += 1;
    }
    index
}

/// Whether the first `len` bytes of `text` are `name`.
pub fn heads(name: &[u8], text: &[u8], len: usize) -> bool {
    if name.len() != len || len > text.len() {
        return false;
    }
    let mut index = 0;
    while index < len {
        if name[index] != text[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// The place of the first of `known` that is the first `len` bytes of
/// `text`, or the number of them.
pub fn find(known: &[Vec<u8>], text: &[u8], len: usize) -> usize {
    let mut index = 0;
    while index < known.len() {
        if heads(&known[index], text, len) {
            return index;
        }
        index += 1;
    }
    index
}

/// `text` from `from` on.
pub fn rest(text: &[u8], from: usize) -> Vec<u8> {
    let mut left = Vec::new();
    let mut index = from;
    while index < text.len() {
        left.push(text[index]);
        index += 1;
    }
    left
}

/// The text before the first `/` is a provider only if it is the id of one of
/// `known`; otherwise the whole text is an id of the session's provider.
pub fn split(text: &[u8], known: &[Vec<u8>], session: usize) -> Named {
    let cut = slash(text);
    if cut < text.len() {
        let provider = find(known, text, cut);
        if provider < known.len() {
            return Named {
                provider,
                id: rest(text, cut + 1),
            };
        }
    }
    Named {
        provider: session,
        id: rest(text, 0),
    }
}

/// A name in full: `provider/id`.
pub fn show(provider: &[u8], id: &[u8]) -> Vec<u8> {
    let mut text = rest(provider, 0);
    text.push(b'/');
    // Not a loop over `id`: two names together have no length this function
    // can bound, so it indexes and counts nothing that would need a proof.
    text.extend_from_slice(id);
    text
}

/// A name in a narrow column: the prefix is dropped only for the session's
/// provider (`own`), and only when the id cannot then be read as another's.
pub fn short(provider: &[u8], id: &[u8], known: &[Vec<u8>], own: bool) -> Vec<u8> {
    let cut = slash(id);
    if own && (cut >= id.len() || find(known, id, cut) >= known.len()) {
        rest(id, 0)
    } else {
        show(provider, id)
    }
}

#[cfg(test)]
mod tests;
