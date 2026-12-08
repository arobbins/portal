use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use topcoat::router::StatusCode;

use idempotency::{Key, check_key, remember_key, stripe_key};

use super::customer::ensure_customer;
use super::stripe_call::{StripeCall, split};
use super::{Unavailable, too_many_attempts};
use crate::action::{
    ActionProblem, ActionResult, Caller, ListedProblem, Outcome, ProblemSpec, authorize, fail,
};
use crate::api_tokens::lifecycle::token_name;
use crate::billing::catalog::{PaidPrice, is_price_id, load_catalog};
use crate::billing::queries::{CheckoutRequest, query_get_current_subscription};
use crate::env::Env;
use crate::permission::Permission;
use crate::routes::{CHECKOUT_CANCELLED_PATH, CHECKOUT_PAID_PATH};
use crate::stripe::{Request, Stripe, url_in};
use crate::user::events::{AccountEventKind, BillingEventKind, EventSource, record_event};

mod idempotency;

pub const PRICE_FIELD: &str = "price";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "Start a Stripe Checkout for one of the offered prices.")]
pub struct StartCheckout {
    #[schemars(
        description = "The Stripe price id to subscribe to (price_…), from the plans list.",
        length(max = 255)
    )]
    pub price: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(description = "A Stripe Checkout link for the token's account.")]
pub struct CheckoutLink {
    #[schemars(
        description = "Open this Stripe-hosted page to pay; the plan changes once Stripe confirms the payment."
    )]
    pub checkout_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckoutProblem {
    AlreadySubscribed,
    UnknownPrice,
    InvalidIdempotencyKey,
    IdempotencyKeyReused,
    TooManyAttempts,
    Unavailable,
}

impl CheckoutProblem {
    pub const ALL: [Self; 6] = [
        Self::AlreadySubscribed,
        Self::UnknownPrice,
        Self::InvalidIdempotencyKey,
        Self::IdempotencyKeyReused,
        Self::TooManyAttempts,
        Self::Unavailable,
    ];
}

impl ListedProblem for CheckoutProblem {
    fn all() -> &'static [Self] {
        &Self::ALL
    }
}

impl ActionProblem for CheckoutProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::AlreadySubscribed => ProblemSpec::new(
                "already_subscribed",
                "This account already has a subscription. Change or cancel it with Manage billing in the app.",
            )
            .with_status(StatusCode::CONFLICT),
            Self::UnknownPrice => ProblemSpec::new(
                "unknown_price",
                "That price isn't offered. List the plans and pass one of their price ids.",
            )
            .on_field(PRICE_FIELD),
            Self::InvalidIdempotencyKey => ProblemSpec::new(
                "invalid_idempotency_key",
                "The Idempotency-Key header must be 1 to 255 visible ASCII characters.",
            )
            .with_status(StatusCode::BAD_REQUEST),
            Self::IdempotencyKeyReused => ProblemSpec::new(
                "idempotency_key_reused",
                "This Idempotency-Key was already used for a different price. Use a new key.",
            ),
            Self::TooManyAttempts => too_many_attempts(),
            Self::Unavailable => Unavailable.spec(),
        }
    }
}

pub async fn start_checkout(
    env: &Env<'_>,
    caller: &Caller,
    input: &StartCheckout,
) -> ActionResult<CheckoutLink, CheckoutProblem> {
    authorize!(caller.require(Permission::StartCheckout));
    let Some(stripe) = env.stripe() else {
        return fail(CheckoutProblem::Unavailable);
    };
    if is_subscribed(env, caller).await? {
        return fail(CheckoutProblem::AlreadySubscribed);
    }
    let key = match check_key(env, caller, &input.price).await? {
        Ok(Key::Replay(url)) => return Ok(Ok(CheckoutLink { checkout_url: url })),
        Ok(Key::Fresh(key)) => key,
        Err(problem) => return fail(problem),
    };
    let price = match check_limit_and_price(env, stripe, caller, input).await? {
        Ok(price) => price,
        Err(problem) => return fail(problem),
    };
    let url = match split(create_session(env, stripe, caller, &price, key.as_deref()).await)? {
        Ok(url) => url,
        Err(error) => {
            tracing::warn!("checkout unavailable: {error}");
            return fail(CheckoutProblem::Unavailable);
        }
    };
    store_checkout(env, caller, &price, key.as_deref(), &url).await?;

    Ok(Ok(CheckoutLink { checkout_url: url }))
}

async fn is_subscribed(env: &Env<'_>, caller: &Caller) -> Result<bool, sqlx::Error> {
    let current = query_get_current_subscription(caller.owner_id(), env.db()).await?;
    Ok(current.is_some())
}

async fn check_limit_and_price(
    env: &Env<'_>,
    stripe: &Stripe,
    caller: &Caller,
    input: &StartCheckout,
) -> Outcome<PaidPrice, CheckoutProblem> {
    if !env
        .limits()
        .allow_billing_session(caller.owner_id())
        .await?
    {
        return fail(CheckoutProblem::TooManyAttempts);
    }
    if !is_price_id(&input.price) {
        return fail(CheckoutProblem::UnknownPrice);
    }
    match load_catalog(stripe).await {
        Ok(catalog) => match catalog.price(&input.price) {
            Some(price) => Ok(Ok(price.clone())),
            None => fail(CheckoutProblem::UnknownPrice),
        },
        Err(error) => {
            tracing::warn!("checkout unavailable: {error}");
            fail(CheckoutProblem::Unavailable)
        }
    }
}

async fn create_session(
    env: &Env<'_>,
    stripe: &Stripe,
    caller: &Caller,
    price: &PaidPrice,
    key: Option<&str>,
) -> StripeCall<String> {
    let customer = ensure_customer(env, stripe, &caller.user).await?;
    let success = env.app.url(CHECKOUT_PAID_PATH);
    let cancel = env.app.url(CHECKOUT_CANCELLED_PATH);
    let user = caller.user.public_id.as_str();
    let form = [
        ("mode", "subscription"),
        ("customer", customer.as_str()),
        ("line_items[0][price]", price.price_id.as_str()),
        ("line_items[0][quantity]", "1"),
        ("success_url", success.as_str()),
        ("cancel_url", cancel.as_str()),
        ("client_reference_id", user),
        ("metadata[user]", user),
        ("subscription_data[metadata][user]", user),
    ];
    let scoped_key = stripe_key(user, key);
    let request = Request::post("/v1/checkout/sessions", &form).idempotent(scoped_key.as_deref());
    let session = stripe.send(request).await?;
    Ok(url_in(&session, "Checkout")?)
}

async fn store_checkout(
    env: &Env<'_>,
    caller: &Caller,
    price: &PaidPrice,
    key: Option<&str>,
    url: &str,
) -> topcoat::Result<()> {
    let token = match caller.api_token_id() {
        Some(id) => token_name(id, caller.owner_id(), env.db()).await?,
        None => None,
    };
    let mut tx = env.db().begin().await?;
    let request = CheckoutRequest {
        price_id: price.price_id.clone(),
        checkout_url: url.to_string(),
    };
    remember_key(caller, key, request, &mut tx).await?;
    if token.is_some() || caller.app().is_some() {
        let mut detail = json!({
            "plan": price.plan_key,
            "plan_name": price.plan_name,
            "price": price.price_id,
        });
        if let Some(token) = token {
            detail["token"] = json!(token);
        }
        let kind = AccountEventKind::Billing(BillingEventKind::CheckoutStarted);
        record_event(env, &EventSource::of(caller), kind, detail, &mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
