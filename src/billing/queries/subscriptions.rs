use sqlx::PgExecutor;
use time::OffsetDateTime;

use crate::billing::subscription::{Subscription, SubscriptionState, SubscriptionStatus};
use crate::ids::UserId;

pub struct StoredPlan {
    pub plan_key: String,
    pub plan_name: String,
    pub price_id: String,
}

pub async fn query_get_subscription_plan(
    stripe_subscription_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<StoredPlan>, sqlx::Error> {
    sqlx::query_as!(
        StoredPlan,
        "SELECT plan_key, plan_name, price_id FROM subscriptions WHERE stripe_subscription_id = $1",
        stripe_subscription_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_get_current_subscription(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Option<Subscription>, sqlx::Error> {
    sqlx::query_as!(
        Subscription,
        r#"SELECT id, user_id AS "user_id: UserId", stripe_subscription_id, plan_key, plan_name, price_id,
            status AS "status: SubscriptionStatus", current_period_end, ends_at, last_event_at,
            synced_at
        FROM subscriptions WHERE user_id = $1 AND status <> 'ended'
        ORDER BY created_at DESC, id DESC LIMIT 1"#,
        user_id.get(),
    )
    .fetch_optional(db)
    .await
}

pub struct SubscriptionRecord {
    pub stripe_subscription_id: String,
    pub plan_key: String,
    pub plan_name: String,
    pub status: SubscriptionStatus,
    pub current_period_end: OffsetDateTime,
    pub ends_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

pub async fn query_list_subscriptions(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Vec<SubscriptionRecord>, sqlx::Error> {
    sqlx::query_as!(
        SubscriptionRecord,
        r#"SELECT stripe_subscription_id, plan_key, plan_name,
            status AS "status: SubscriptionStatus", current_period_end, ends_at, created_at
        FROM subscriptions WHERE user_id = $1 ORDER BY created_at DESC, id DESC"#,
        user_id.get(),
    )
    .fetch_all(db)
    .await
}

pub async fn query_has_any_subscription(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM subscriptions WHERE user_id = $1) AS "found!""#,
        user_id.get(),
    )
    .fetch_one(db)
    .await?;

    Ok(found)
}

pub async fn query_lock_subscription(
    stripe_subscription_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<Subscription>, sqlx::Error> {
    sqlx::query_as!(
        Subscription,
        r#"SELECT id, user_id AS "user_id: UserId", stripe_subscription_id, plan_key, plan_name, price_id,
            status AS "status: SubscriptionStatus", current_period_end, ends_at, last_event_at,
            synced_at
        FROM subscriptions WHERE stripe_subscription_id = $1 FOR UPDATE"#,
        stripe_subscription_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_insert_subscription(
    user_id: UserId,
    state: &SubscriptionState,
    at: OffsetDateTime,
    synced_at: Option<OffsetDateTime>,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO subscriptions (user_id, stripe_subscription_id, plan_key, plan_name, price_id, status, current_period_end, ends_at, last_event_at, synced_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        user_id.get(),
        state.stripe_subscription_id,
        state.plan_key,
        state.plan_name,
        state.price_id,
        state.status.as_str(),
        state.current_period_end,
        state.ends_at,
        at,
        synced_at,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_update_subscription(
    id: i32,
    state: &SubscriptionState,
    at: OffsetDateTime,
    synced_at: Option<OffsetDateTime>,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE subscriptions SET plan_key = $2, plan_name = $3, price_id = $4, status = $5,
            current_period_end = $6, ends_at = $7, last_event_at = GREATEST(last_event_at, $8),
            synced_at = GREATEST(synced_at, $9), updated_at = now()
        WHERE id = $1",
        id,
        state.plan_key,
        state.plan_name,
        state.price_id,
        state.status.as_str(),
        state.current_period_end,
        state.ends_at,
        at,
        synced_at,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_update_subscription_status(
    id: i32,
    status: SubscriptionStatus,
    at: OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE subscriptions SET status = $2, last_event_at = $3, updated_at = now() WHERE id = $1",
        id,
        status.as_str(),
        at,
    )
    .execute(db)
    .await?;

    Ok(())
}
