pub mod actions;
pub mod api;
mod emails;
pub mod export;
pub mod newsletters;
pub mod notifications;
pub mod pages;
mod queries;
pub mod unsubscribe;

use sqlx::PgExecutor;

use crate::ids::UserId;
use newsletters::Newsletter;
use notifications::NotificationTopic;

pub async fn subscribed(
    user_id: UserId,
    newsletter: Newsletter,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let opted_out = queries::query_get_newsletter_opt_out(user_id, newsletter, db).await?;
    Ok(!opted_out)
}

pub async fn newsletters_of(
    user_id: UserId,
    db: &sqlx::PgPool,
) -> Result<Vec<(Newsletter, bool)>, sqlx::Error> {
    let mut choices = Vec::new();
    for newsletter in Newsletter::ALL {
        choices.push((newsletter, subscribed(user_id, newsletter, db).await?));
    }
    Ok(choices)
}

pub async fn sends(
    user_id: UserId,
    topic: NotificationTopic,
    db: &mut sqlx::PgConnection,
) -> Result<bool, sqlx::Error> {
    Ok(wants(user_id, topic, &mut *db).await?
        && crate::deliverability::receives_optional_email(user_id, &mut *db).await?)
}

pub async fn wants(
    user_id: UserId,
    topic: NotificationTopic,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let opted_out = queries::query_get_opt_out(user_id, topic, db).await?;
    Ok(!opted_out)
}
