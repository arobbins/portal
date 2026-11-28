use sqlx::PgExecutor;
use time::OffsetDateTime;

use crate::ids::UserId;

mod checkout_requests;
mod subscriptions;

pub use checkout_requests::*;
pub use subscriptions::*;

pub async fn query_get_customer_id(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT stripe_customer_id FROM billing_customers WHERE user_id = $1",
        user_id.get(),
    )
    .fetch_optional(db)
    .await
}

pub async fn query_insert_customer(
    user_id: UserId,
    customer_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO billing_customers (user_id, stripe_customer_id) VALUES ($1, $2) ON CONFLICT (user_id) DO NOTHING",
        user_id.get(),
        customer_id,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_lock_customer(
    customer_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<UserId>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT user_id AS "user_id: UserId" FROM billing_customers WHERE stripe_customer_id = $1 FOR UPDATE"#,
        customer_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_lock_customer_of_user(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT stripe_customer_id FROM billing_customers WHERE user_id = $1 FOR UPDATE",
        user_id.get(),
    )
    .fetch_optional(db)
    .await
}

pub async fn query_lock_customer_of_public_user(
    public_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT c.stripe_customer_id FROM billing_customers c JOIN users u ON u.id = c.user_id WHERE u.public_id = $1 FOR UPDATE OF c",
        public_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_lock_customer_of_subscription(
    stripe_subscription_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<UserId>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT c.user_id AS "user_id: UserId" FROM billing_customers c JOIN subscriptions s ON s.user_id = c.user_id WHERE s.stripe_subscription_id = $1 FOR UPDATE OF c"#,
        stripe_subscription_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_get_user_of_customer(
    customer_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<UserId>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT user_id AS "user_id: UserId" FROM billing_customers WHERE stripe_customer_id = $1"#,
        customer_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_stripe_event_seen(
    event_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let seen = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM stripe_events WHERE event_id = $1) AS "seen!""#,
        event_id,
    )
    .fetch_one(db)
    .await?;

    Ok(seen)
}

pub async fn query_record_stripe_event(
    event_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "INSERT INTO stripe_events (event_id) VALUES ($1) ON CONFLICT DO NOTHING",
        event_id,
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn query_record_duplicate_subscription(
    stripe_subscription_id: &str,
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "INSERT INTO duplicate_subscriptions (stripe_subscription_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        stripe_subscription_id,
        user_id.get(),
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn query_record_cancelled_subscription(
    stripe_subscription_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO cancelled_subscriptions (stripe_subscription_id) VALUES ($1) ON CONFLICT DO NOTHING",
        stripe_subscription_id,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_cancelled_subscription_seen(
    stripe_subscription_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let seen = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM cancelled_subscriptions WHERE stripe_subscription_id = $1) AS "seen!""#,
        stripe_subscription_id,
    )
    .fetch_one(db)
    .await?;

    Ok(seen)
}

pub async fn query_delete_old_cancelled_subscriptions(
    cutoff: OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!(
        "DELETE FROM cancelled_subscriptions WHERE created_at < $1",
        cutoff
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected())
}

pub async fn query_delete_old_stripe_events(
    cutoff: OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!("DELETE FROM stripe_events WHERE received_at < $1", cutoff)
        .execute(db)
        .await?;

    Ok(result.rows_affected())
}
