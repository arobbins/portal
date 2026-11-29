use sqlx::PgConnection;
use time::OffsetDateTime;

use super::detail::{EventDetail, log};
use super::{Applied, refusal};
use crate::billing::queries::{
    query_lock_customer_of_subscription, query_lock_subscription, query_update_subscription_status,
};
use crate::billing::subscription::SubscriptionStatus;
use crate::billing::webhook::Snapshot;
use crate::env::Env;
use crate::user::events::{AccountEventKind, BillingEventKind};

pub(super) async fn apply_invoice(
    env: &Env<'_>,
    subscription: &str,
    paid: bool,
    at: OffsetDateTime,
    tx: &mut PgConnection,
) -> topcoat::Result<Applied> {
    if query_lock_customer_of_subscription(subscription, &mut *tx)
        .await?
        .is_none()
    {
        return Ok(Applied::UnknownSubscription);
    }
    let Some(before) = query_lock_subscription(subscription, &mut *tx).await? else {
        return Ok(Applied::UnknownSubscription);
    };
    if let Some(refused) = refusal(&before, at, Snapshot::AsSent) {
        return Ok(refused);
    }
    let status = match (paid, before.status) {
        (true, SubscriptionStatus::PastDue) if before.ends_at.is_some() => {
            SubscriptionStatus::Cancelling
        }
        (true, SubscriptionStatus::PastDue) => SubscriptionStatus::Active,
        (true, status) => status,
        (false, _) => SubscriptionStatus::PastDue,
    };
    query_update_subscription_status(before.id, status, at, &mut *tx).await?;
    if !paid && before.status != SubscriptionStatus::PastDue {
        log(
            env,
            before.user_id,
            AccountEventKind::Billing(BillingEventKind::PaymentFailed),
            EventDetail::of_row(&before),
            &mut *tx,
        )
        .await?;
    }
    Ok(Applied::Changed)
}
