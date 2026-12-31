//! A credential with the origins it may be sent to, and the one place where
//! it is put on a request. `native::provider::attach` decides (#1118); this
//! module numbers the origins for it: scheme, host and port as the `url`
//! crate, which the client itself parses with, normalises them.
use super::Provider;
use crate::provider::Secret;
use url::{Origin, Url};
use writfold_core::native::provider::{Wear, attach};

/// Said of an address that would carry a credential in the clear.
pub const UNSAFE: &str = "the base URL must be https (http only for this machine)";

/// The origin of an address, if it has one that can be compared.
pub fn origin(address: &str) -> Option<Origin> {
    Some(Url::parse(address).ok()?.origin()).filter(Origin::is_tuple)
}

/// Whether what is sent to `address` cannot be read on the way: TLS, or
/// this machine. No credential goes on a request for any other.
pub fn private(address: &str) -> bool {
    let Some(origin) = origin(address) else {
        return false;
    };
    match &origin {
        Origin::Tuple(scheme, ..) => scheme == "https" || (scheme == "http" && local(&origin)),
        Origin::Opaque(_) => false,
    }
}

/// Whether an origin is this machine's.
fn local(origin: &Origin) -> bool {
    let Origin::Tuple(_, host, _) = origin else {
        return false;
    };
    matches!(
        host.to_string().as_str(),
        "localhost" | "127.0.0.1" | "[::1]"
    )
}

/// Whether `address` matches one of `provider`'s declared sign-in places.
fn is_declared_place(provider: &Provider, address: &str) -> bool {
    let Some(given) = origin(address) else {
        return false;
    };
    provider
        .sign_ins
        .iter()
        .flat_map(|way| way.places.iter())
        .any(|(place, _)| origin(place).as_ref() == Some(&given))
}

/// A secret and where it may go. It has no way onto a request but
/// [`Held::authorize`].
#[derive(Clone, Debug)]
pub struct Held {
    secret: Secret,
    own: Vec<Origin>,
}

impl Held {
    /// `provider`'s sign-in: its chosen place's origin (when the provider has
    /// distinct host places such as Kimi outside China vs China, the key goes
    /// ONLY to the chosen host), else its row's origin plus any gateway the
    /// operator named in the environment for an API key. A plan's token
    /// follows the operator only to this machine.
    pub fn of(provider: &Provider, secret: Secret, plan: bool, named: Option<&str>) -> Self {
        if let Some(addr) = named
            && is_declared_place(provider, addr)
            && let Some(place_origin) = origin(addr)
        {
            return Held {
                secret,
                own: vec![place_origin],
            };
        }
        let named = named.and_then(origin);
        let named = named.filter(|origin| !plan || local(origin));
        Held {
            secret,
            own: origin(provider.base).into_iter().chain(named).collect(),
        }
    }

    /// A secret with the origins of `addresses` and no other.
    pub fn at(secret: Secret, addresses: &[&str]) -> Self {
        Held {
            secret,
            own: addresses.iter().filter_map(|one| origin(one)).collect(),
        }
    }

    /// Whether a request for `address` would carry the secret.
    pub fn reaches(&self, address: &str) -> bool {
        let Some(host) = origin(address) else {
            return false;
        };
        // The kernel compares numbers: an origin's number is its place among
        // the secret's own, and every other origin has one past them.
        let number = |one: &Origin| {
            let place = self.own.iter().position(|known| known == one);
            place.map_or(u64::MAX, |place| u64::try_from(place).unwrap_or(u64::MAX))
        };
        let own: Vec<u64> = self.own.iter().map(number).collect();
        attach(&own, number(&host)) == Wear::Attach
    }

    /// Return the `Authorization` header value for `url`, or refuse the
    /// request if `url` is not private or not in the secret's allowed origins.
    pub fn authorize_header(&self, url: &str) -> Result<String, String> {
        if !private(url) {
            return Err(UNSAFE.to_owned());
        }
        if !self.reaches(url) {
            return Err("this sign-in is not for that address: nothing was sent".to_owned());
        }
        Ok(format!("Bearer {}", self.secret.reveal()))
    }

    /// Put the secret on `request`, or refuse the request: nothing is sent
    /// to an origin that is not the secret's own.
    pub fn authorize(&self, request: ureq::Request) -> Result<ureq::Request, String> {
        let value = self.authorize_header(request.url())?;
        Ok(request.set("Authorization", &value))
    }

    /// The secret, for what is not a request: hiding it in text.
    pub fn secret(&self) -> &Secret {
        &self.secret
    }
}
