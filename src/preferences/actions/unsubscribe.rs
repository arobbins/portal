use sqlx::PgConnection;
use topcoat::router::StatusCode;

use crate::ids::UserId;

use super::notifications::set_topic;
use crate::account::tabs::AccountSection;
use crate::action::{ActionProblem, Outcome, ProblemSpec, fail};
use crate::env::Env;
use crate::jobs::enqueue;
use crate::mail::SendEmail;
use crate::preferences::emails::alerts_turned_off_email;
use crate::preferences::notifications::NotificationTopic;
use crate::preferences::unsubscribe::{LinkTarget, verify_link};
use crate::preferences::wants;
use crate::user::events::EventSource;
use crate::user::queries::{query_get_user_by_id, query_lock_user};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsubscribeProblem {
    InvalidLink,
}

impl ActionProblem for UnsubscribeProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::InvalidLink => ProblemSpec::new("invalid_link", "This link isn't valid.")
                .with_status(StatusCode::BAD_REQUEST),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopicChoice {
    pub topic: NotificationTopic,
    pub on: bool,
}

pub async fn check_unsubscribe_link(
    env: &Env<'_>,
    token: &str,
) -> Outcome<TopicChoice, UnsubscribeProblem> {
    let Some(LinkTarget { user_id, topic }) =
        verify_link(&env.app.config.app_secret, token, env.db()).await?
    else {
        return fail(UnsubscribeProblem::InvalidLink);
    };
    let on = wants(user_id, topic, env.db()).await?;
    Ok(Ok(TopicChoice { topic, on }))
}

pub async fn set_topic_from_link(
    env: &Env<'_>,
    token: &str,
    on: bool,
) -> Outcome<TopicChoice, UnsubscribeProblem> {
    let Some(LinkTarget { user_id, topic }) =
        verify_link(&env.app.config.app_secret, token, env.db()).await?
    else {
        return fail(UnsubscribeProblem::InvalidLink);
    };
    let mut tx = env.db().begin().await?;
    query_lock_user(user_id, &mut *tx).await?;
    let source = EventSource::email_link(user_id);
    let changed = set_topic(env, &source, topic, on, &mut tx).await?;
    if changed && !on {
        notify_turned_off(env, user_id, &mut tx).await?;
    }
    tx.commit().await?;

    Ok(Ok(TopicChoice { topic, on }))
}

async fn notify_turned_off(
    env: &Env<'_>,
    user_id: UserId,
    tx: &mut PgConnection,
) -> topcoat::Result<()> {
    let Some(user) = query_get_user_by_id(user_id, &mut *tx).await? else {
        return Ok(());
    };
    if env.limits().allow_security_email_to(&user.email).await? {
        let settings_url = env.app.url(&AccountSection::Notifications.path());
        let notice = alerts_turned_off_email(&user.email, &settings_url);
        enqueue(&SendEmail(notice), &mut *tx).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
