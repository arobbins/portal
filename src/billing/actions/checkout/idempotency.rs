use sqlx::PgConnection;

use super::CheckoutProblem;
use crate::action::{Caller, Outcome, fail};
use crate::billing::queries::{
    CheckoutRequest, query_get_checkout_request, query_insert_checkout_request,
};
use crate::env::Env;

const MAX_IDEMPOTENCY_KEY_LENGTH: usize = 255;

pub(super) enum Key {
    Replay(String),
    Fresh(Option<String>),
}

fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_IDEMPOTENCY_KEY_LENGTH
        && key.bytes().all(|byte| byte.is_ascii_graphic())
}

pub(super) async fn check_key(
    env: &Env<'_>,
    caller: &Caller,
    price_id: &str,
) -> Outcome<Key, CheckoutProblem> {
    let Some(key) = env.idempotency_key else {
        return Ok(Ok(Key::Fresh(None)));
    };
    if !is_valid_key(key) {
        return fail(CheckoutProblem::InvalidIdempotencyKey);
    }
    match query_get_checkout_request(caller.owner_id(), key, env.db()).await? {
        Some(stored) if stored.price_id == price_id => Ok(Ok(Key::Replay(stored.checkout_url))),
        Some(_) => fail(CheckoutProblem::IdempotencyKeyReused),
        None => Ok(Ok(Key::Fresh(Some(key.to_string())))),
    }
}

pub(super) fn stripe_key(user_public_id: &str, key: Option<&str>) -> Option<String> {
    key.map(|key| format!("checkout-{user_public_id}-{key}"))
}

pub(super) async fn remember_key(
    caller: &Caller,
    key: Option<&str>,
    request: CheckoutRequest,
    tx: &mut PgConnection,
) -> Result<(), sqlx::Error> {
    if let Some(key) = key {
        query_insert_checkout_request(caller.owner_id(), key, &request, tx).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_one_to_255_visible_ascii_characters() {
        assert!(is_valid_key("order-42"));
        assert!(is_valid_key(&"k".repeat(MAX_IDEMPOTENCY_KEY_LENGTH)));
        assert!(!is_valid_key(""));
        assert!(!is_valid_key(&"k".repeat(MAX_IDEMPOTENCY_KEY_LENGTH + 1)));
        assert!(!is_valid_key("has space"));
        assert!(!is_valid_key("naïve"));
    }

    #[test]
    fn the_stripe_key_is_scoped_to_the_user() {
        assert_eq!(
            stripe_key("usr_1", Some("k")).as_deref(),
            Some("checkout-usr_1-k")
        );
        assert_eq!(stripe_key("usr_1", None), None);
    }
}
