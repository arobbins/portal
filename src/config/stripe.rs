use super::reader::Reader;
use super::urls::is_https_or_loopback;
use crate::stripe::{DEFAULT_API_BASE, Stripe};

pub(super) fn parse_stripe(reader: &mut Reader<'_>) -> Option<Stripe> {
    let secret_key = reader.optional("STRIPE_SECRET_KEY");
    let webhook_secret = reader.optional("STRIPE_WEBHOOK_SECRET");
    let api_base = reader
        .optional_url("STRIPE_API_BASE")
        .unwrap_or_else(|| DEFAULT_API_BASE.to_string());
    if !is_https_or_loopback(&api_base) {
        reader.problems.push(format!(
            "STRIPE_API_BASE must use https unless it's this machine (got `{api_base}`)"
        ));
    }
    match (secret_key, webhook_secret) {
        (Some(secret_key), Some(webhook_secret)) => {
            Some(Stripe::new(secret_key, webhook_secret, api_base))
        }
        (None, None) => None,
        _ => {
            reader.problems.push(
                "STRIPE_SECRET_KEY and STRIPE_WEBHOOK_SECRET must be set together (leave both empty to turn billing off)".to_string(),
            );
            None
        }
    }
}
