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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InvoiceOutcome {
    Paid,
    Failed,
}

fn status_after(
    outcome: InvoiceOutcome,
    before: SubscriptionStatus,
    ends: bool,
) -> SubscriptionStatus {
    match (outcome, before) {
        (InvoiceOutcome::Paid, SubscriptionStatus::PastDue) if ends => {
            SubscriptionStatus::Cancelling
        }
        (InvoiceOutcome::Paid, SubscriptionStatus::PastDue) => SubscriptionStatus::Active,
        (InvoiceOutcome::Paid, status) => status,
        (InvoiceOutcome::Failed, _) => SubscriptionStatus::PastDue,
    }
}

pub(super) async fn apply_invoice(
    env: &Env<'_>,
    subscription: &str,
    outcome: InvoiceOutcome,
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
    let status = status_after(outcome, before.status, before.ends_at.is_some());
    query_update_subscription_status(before.id, status, at, &mut *tx).await?;
    if outcome == InvoiceOutcome::Failed && before.status != SubscriptionStatus::PastDue {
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

#[cfg(test)]
mod tests {
    use super::*;
    use InvoiceOutcome::{Failed, Paid};
    use SubscriptionStatus::{Active, Cancelling, Ended, PastDue};

    #[test]
    fn a_paid_invoice_recovers_a_past_due_subscription() {
        assert_eq!(status_after(Paid, PastDue, false), Active);
        assert_eq!(status_after(Paid, PastDue, true), Cancelling);
    }

    #[test]
    fn a_paid_invoice_leaves_other_statuses_alone() {
        for status in [Active, Cancelling, Ended] {
            assert_eq!(status_after(Paid, status, false), status);
            assert_eq!(status_after(Paid, status, true), status);
        }
    }

    #[test]
    fn a_failed_payment_makes_it_past_due() {
        for status in [Active, Cancelling, PastDue, Ended] {
            assert_eq!(status_after(Failed, status, false), PastDue);
        }
    }
}
