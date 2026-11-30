use sqlx::PgExecutor;

use super::newsletters::Newsletter;
use super::notifications::NotificationTopic;

use crate::ids::UserId;

pub async fn query_get_opt_out(
    user_id: UserId,
    topic: NotificationTopic,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM notification_opt_outs WHERE user_id = $1 AND topic = $2) AS "found!""#,
        user_id.get(),
        topic as NotificationTopic,
    )
    .fetch_one(db)
    .await?;

    Ok(found)
}

pub async fn query_insert_opt_out(
    user_id: UserId,
    topic: NotificationTopic,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "INSERT INTO notification_opt_outs (user_id, topic) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        user_id.get(),
        topic as NotificationTopic,
    )
    .execute(db)
    .await?;

    Ok(done.rows_affected() > 0)
}

pub async fn query_delete_opt_out(
    user_id: UserId,
    topic: NotificationTopic,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM notification_opt_outs WHERE user_id = $1 AND topic = $2",
        user_id.get(),
        topic as NotificationTopic,
    )
    .execute(db)
    .await?;

    Ok(done.rows_affected() > 0)
}

pub async fn query_get_newsletter_opt_out(
    user_id: UserId,
    newsletter: Newsletter,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM newsletter_opt_outs WHERE user_id = $1 AND newsletter = $2) AS "found!""#,
        user_id.get(),
        newsletter as Newsletter,
    )
    .fetch_one(db)
    .await?;

    Ok(found)
}

pub async fn query_insert_newsletter_opt_out(
    user_id: UserId,
    newsletter: Newsletter,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "INSERT INTO newsletter_opt_outs (user_id, newsletter) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        user_id.get(),
        newsletter as Newsletter,
    )
    .execute(db)
    .await?;

    Ok(done.rows_affected() > 0)
}

pub async fn query_delete_newsletter_opt_out(
    user_id: UserId,
    newsletter: Newsletter,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM newsletter_opt_outs WHERE user_id = $1 AND newsletter = $2",
        user_id.get(),
        newsletter as Newsletter,
    )
    .execute(db)
    .await?;

    Ok(done.rows_affected() > 0)
}
