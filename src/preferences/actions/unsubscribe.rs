use serde_json::json;
use sqlx::PgConnection;
use topcoat::router::StatusCode;

use crate::ids::UserId;

use crate::account::tabs::AccountSection;
use crate::action::{ActionProblem, Outcome, ProblemSpec, fail};
use crate::env::Env;
use crate::jobs::enqueue;
use crate::mail::SendEmail;
use crate::preferences::emails::alerts_turned_off_email;
use crate::preferences::notifications::{NotificationTopic, wants};
use crate::preferences::queries::{query_delete_opt_out, query_insert_opt_out};
use crate::preferences::unsubscribe::{LinkTarget, verify_link};
use crate::user::events::{AccountEventKind, EventSource, record_event};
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
    let changed = if on {
        query_delete_opt_out(user_id, topic, &mut *tx).await?
    } else {
        query_insert_opt_out(user_id, topic, &mut *tx).await?
    };
    if changed {
        let source = EventSource::email_link(user_id);
        let kind = AccountEventKind::NotificationsUpdated;
        record_event(
            env,
            &source,
            kind,
            json!({ "sign_in_alerts": on }),
            &mut *tx,
        )
        .await?;
    }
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
