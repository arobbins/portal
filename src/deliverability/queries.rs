use sqlx::PgExecutor;
use time::OffsetDateTime;

use super::model::{EmailMark, UndeliverableReason};
use crate::ids::UserId;

pub struct NewMark<'a> {
    pub user_id: UserId,
    pub email: &'a str,
    pub reason: UndeliverableReason,
    pub bounce_id: i64,
    pub reported_at: OffsetDateTime,
}

pub async fn query_get_email_mark(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Option<EmailMark>, sqlx::Error> {
    sqlx::query_as!(
        EmailMark,
        r#"SELECT email, reason AS "reason: UndeliverableReason", bounce_id, reported_at FROM email_deliverability WHERE user_id = $1"#,
        user_id.get(),
    )
    .fetch_optional(db)
    .await
}

pub async fn query_mark_email_undeliverable(
    mark: &NewMark<'_>,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let marked: Option<i32> = sqlx::query_scalar!(
        r#"INSERT INTO email_deliverability (user_id, email, reason, bounce_id, reported_at)
        SELECT id, email, $3, $4, $5 FROM users WHERE id = $1 AND email = $2
        ON CONFLICT (user_id) DO UPDATE
            SET reason = EXCLUDED.reason, bounce_id = EXCLUDED.bounce_id, reported_at = EXCLUDED.reported_at
            WHERE email_deliverability.reason = 'hard_bounce' AND EXCLUDED.reason = 'spam_complaint'
        RETURNING user_id"#,
        mark.user_id.get(),
        mark.email,
        mark.reason.as_str(),
        mark.bounce_id,
        mark.reported_at,
    )
    .fetch_optional(db)
    .await?;

    Ok(marked.is_some())
}

pub async fn query_update_email_mark_bounce(
    user_id: UserId,
    bounce_id: i64,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE email_deliverability SET bounce_id = $2 WHERE user_id = $1 AND reason = 'hard_bounce'",
        user_id.get(),
        bounce_id,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_delete_email_mark(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM email_deliverability WHERE user_id = $1",
        user_id.get()
    )
    .execute(db)
    .await?;

    Ok(done.rows_affected() > 0)
}

pub async fn query_delete_email_mark_by_bounce(
    user_id: UserId,
    bounce_id: i64,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM email_deliverability WHERE user_id = $1 AND bounce_id = $2 AND reason = 'hard_bounce'",
        user_id.get(),
        bounce_id,
    )
    .execute(db)
    .await?;

    Ok(done.rows_affected() > 0)
}

pub async fn query_record_postmark_report(
    bounce_id: i64,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "INSERT INTO postmark_reports (bounce_id) VALUES ($1) ON CONFLICT DO NOTHING",
        bounce_id,
    )
    .execute(db)
    .await?;

    Ok(done.rows_affected() > 0)
}

pub async fn query_delete_old_postmark_reports(
    cutoff: OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM postmark_reports WHERE received_at < $1",
        cutoff
    )
    .execute(db)
    .await?;

    Ok(done.rows_affected())
}
