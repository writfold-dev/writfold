//! Provider endpoint resolution and ChatGPT plan catalog query.
use crate::provider::{Endpoint, Secret, plan};
use crate::providers::reported::Reported;
use crate::providers::{Provider, key::Held};

/// Where requests go: the address the operator's environment names, else the
/// provider's own.
pub(super) fn resolve(provider: &Provider, secret: Secret, plan: bool) -> Result<Endpoint, String> {
    let base = std::env::var(provider.base_var).unwrap_or_else(|_| provider.base.to_owned());
    let base = base.trim_end_matches('/').to_owned();
    let key = Held::of(provider, secret, plan, Some(&base));
    let endpoint = Endpoint::with(base, key);
    endpoint.check()?;
    Ok(endpoint)
}

/// The models the operator's plan offers, asked of the provider now:
/// nothing of the session goes with the request.
pub fn offered(source: &crate::auth::Source, own: &Reported) -> Result<Vec<String>, String> {
    let provider = source.provider();
    let endpoint = resolve(provider, source.resolve()?, true)?;
    if !endpoint.key.reaches(&endpoint.base) {
        return Err(format!(
            "a ChatGPT sign-in works only with {}",
            provider.base
        ));
    }
    let catalog = endpoint.catalog();
    catalog.map(|catalog| {
        for (id, word) in plan::levels(&catalog) {
            own.listed(&id, &word);
        }
        plan::offered(&catalog)
    })
}
