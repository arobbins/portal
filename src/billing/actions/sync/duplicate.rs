use sqlx::PgConnection;

use super::Applied;
use super::detail::{EventDetail, log};
use crate::billing::jobs::CancelStripeSubscription;
use crate::billing::queries::{
    query_cancelled_subscription_seen, query_record_duplicate_subscription,
};
use crate::billing::subscription::{SubscriptionState, SubscriptionStatus};
use crate::billing::webhook::SubscriptionChange;
use crate::env::Env;
use crate::ids::UserId;
use crate::jobs::enqueue;
use crate::user::events::{AccountEventKind, BillingEventKind};
use crate::user::queries::query_get_user_by_public_id;

pub(super) async fn refund_duplicate(
    env: &Env<'_>,
    user_id: UserId,
    state: &SubscriptionState,
    tx: &mut PgConnection,
) -> topcoat::Result<Applied> {
    let subscription = &state.stripe_subscription_id;
    if !query_record_duplicate_subscription(subscription, user_id, &mut *tx).await? {
        return Ok(Applied::Duplicate);
    }
    tracing::warn!(user_id = user_id.get(), subscription = %subscription, "second subscription for one account: cancelling and refunding it at Stripe");
    cancel_and_refund(subscription, tx).await?;
    let kind = AccountEventKind::Billing(BillingEventKind::DuplicateRefunded);
    log(env, user_id, kind, EventDetail::of_state(state), &mut *tx).await?;
    Ok(Applied::Duplicate)
}

pub(super) async fn cancel_for_gone_account(
    change: &SubscriptionChange,
    tx: &mut PgConnection,
) -> topcoat::Result<Applied> {
    let live = change.state.status != SubscriptionStatus::Ended;
    let Some(owner) = change.created_for.as_deref().filter(|_| live) else {
        return Ok(Applied::UnknownCustomer);
    };
    let subscription = &change.state.stripe_subscription_id;
    if query_cancelled_subscription_seen(subscription, &mut *tx).await? {
        return Ok(Applied::AlreadyCancelledOnDeletion);
    }
    if query_get_user_by_public_id(owner, &mut *tx)
        .await?
        .is_some()
    {
        return Ok(Applied::UnknownCustomer);
    }
    tracing::warn!(subscription = %subscription, "subscription for a deleted account: cancelling and refunding it at Stripe");
    cancel_and_refund(subscription, tx).await?;
    Ok(Applied::CancelledForGoneAccount)
}

async fn cancel_and_refund(subscription: &str, tx: &mut PgConnection) -> topcoat::Result<()> {
    let job = CancelStripeSubscription {
        subscription: subscription.to_string(),
        refund: true,
    };
    enqueue(&job, &mut *tx).await?;
    Ok(())
}
