//! Provider endpoint resolution and ChatGPT plan catalog query.
use crate::provider::{Endpoint, Secret, plan};
use crate::providers::reported::Reported;
use crate::providers::{Provider, check_zai_base, key::Held};

/// Where requests go for a signed-in [`crate::auth::Source`]: honours the
/// operator's environment override (`*_BASE_URL`), else the credential's stored
/// place/endpoint (e.g. Kimi outside China vs China, Z.ai pay-as-you-go vs GLM
/// Coding Plan), else the provider row's default `base`.
pub(super) fn resolve_source(
    source: &crate::auth::Source,
    secret: Secret,
) -> Result<Endpoint, String> {
    let provider = source.provider();
    let base = source.base().trim_end_matches('/').to_owned();
    let plan = source.plan();
    if provider.id == "zai" {
        check_zai_base(&base, source.is_plan_key())?;
    }
    let key = Held::of(provider, secret, plan, Some(&base));
    let endpoint = Endpoint::with_wire(base, key, provider.wire, provider.keeps);
    endpoint.check()?;
    Ok(endpoint)
}

/// Where requests go: the address the operator's environment names, else the
/// provider's own.
pub(super) fn resolve(provider: &Provider, secret: Secret, plan: bool) -> Result<Endpoint, String> {
    let base = std::env::var(provider.base_var).unwrap_or_else(|_| provider.base.to_owned());
    let base = base.trim_end_matches('/').to_owned();
    let key = Held::of(provider, secret, plan, Some(&base));
    let endpoint = Endpoint::with_wire(base, key, provider.wire, provider.keeps);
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
