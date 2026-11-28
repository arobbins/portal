use serde_json::json;
use sqlx::PgConnection;

use crate::billing::subscription::{Subscription, SubscriptionState};
use crate::env::Env;
use crate::ids::UserId;
use crate::user::events::{AccountEventKind, BillingEventKind, EventSource, record_event};
use crate::user::queries::query_get_user_by_id;

pub(super) struct EventDetail<'a> {
    plan_key: &'a str,
    plan_name: &'a str,
    subscription: &'a str,
    ends_at: Option<time::OffsetDateTime>,
}

impl<'a> EventDetail<'a> {
    pub(super) fn of_state(state: &'a SubscriptionState) -> Self {
        Self {
            plan_key: &state.plan_key,
            plan_name: &state.plan_name,
            subscription: &state.stripe_subscription_id,
            ends_at: state.ends_at,
        }
    }

    pub(super) fn of_row(row: &'a Subscription) -> Self {
        Self {
            plan_key: &row.plan_key,
            plan_name: &row.plan_name,
            subscription: &row.stripe_subscription_id,
            ends_at: row.ends_at,
        }
    }
}

pub(super) async fn log(
    env: &Env<'_>,
    user_id: UserId,
    kind: AccountEventKind,
    event: EventDetail<'_>,
    tx: &mut PgConnection,
) -> topcoat::Result<()> {
    let mut detail = json!({
        "plan": event.plan_key,
        "plan_name": event.plan_name,
        "subscription": event.subscription,
    });
    if kind == AccountEventKind::Billing(BillingEventKind::SubscriptionCancelled)
        && let Some(ends_at) = event.ends_at
        && let Some(user) = query_get_user_by_id(user_id, &mut *tx).await?
    {
        detail["ends_on"] = json!(user.zone().date(ends_at));
    }
    record_event(env, &EventSource::stripe(user_id), kind, detail, &mut *tx).await
}
