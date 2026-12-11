use serde_json::json;
use sqlx::PgConnection;
use topcoat::router::StatusCode;

use crate::action::{ActionProblem, Outcome, ProblemSpec, fail};
use crate::auth::emails::email_changed_email;
use crate::auth::links::expired_link;
use crate::auth::queries::{
    StoredLink, query_consume_user_token, query_delete_user_tokens, query_get_valid_user_token,
};
use crate::auth::token_purpose::TokenPurpose;
use crate::devices::lifecycle::{end_every_device, end_other_devices};
use crate::env::Env;
use crate::ids::UserId;
use crate::jobs::enqueue;
use crate::mail::SendEmail;
use crate::secret::hash_secret;
use crate::user::events::{AccountEventKind, EventSource, record_event};
use crate::user::model::User;
use crate::user::queries::{query_get_user_by_id, query_lock_user, query_update_user_email};

const PURPOSE: TokenPurpose = TokenPurpose::EmailChange;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmEmailProblem {
    ExpiredLink,
    EmailTaken,
}

impl ActionProblem for ConfirmEmailProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::ExpiredLink => expired_link(),
            Self::EmailTaken => ProblemSpec::new(
                "email_taken",
                "This email address now belongs to another account, so your email wasn't changed.",
            )
            .with_status(StatusCode::CONFLICT),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingEmailChange {
    pub user_id: UserId,
    pub new_email: String,
}

pub async fn pending_email_change(
    env: &Env<'_>,
    token: &str,
) -> topcoat::Result<Option<PendingEmailChange>> {
    let link =
        query_get_valid_user_token(PURPOSE, &hash_secret(token), env.now(), env.db()).await?;
    Ok(link.and_then(pending))
}

fn pending(link: StoredLink) -> Option<PendingEmailChange> {
    Some(PendingEmailChange {
        user_id: link.user_id,
        new_email: link.payload?,
    })
}

pub async fn confirm_email_change(
    env: &Env<'_>,
    token: &str,
    keep_device: Option<&str>,
) -> Outcome<User, ConfirmEmailProblem> {
    let token_hash = hash_secret(token);
    let found = query_get_valid_user_token(PURPOSE, &token_hash, env.now(), env.db()).await?;
    let Some(found) = found.and_then(pending) else {
        return fail(ConfirmEmailProblem::ExpiredLink);
    };
    let mut tx = env.db().begin().await?;
    query_lock_user(found.user_id, &mut *tx).await?;
    let consumed = query_consume_user_token(PURPOSE, &token_hash, env.now(), &mut *tx).await?;
    let Some(link) = consumed.and_then(pending) else {
        return fail(ConfirmEmailProblem::ExpiredLink);
    };
    let Some((old_email, user)) = switch_email(&link, &mut tx).await? else {
        return fail(ConfirmEmailProblem::EmailTaken);
    };
    match keep_device {
        Some(device) => end_other_devices(link.user_id, device, &mut *tx).await?,
        None => end_every_device(link.user_id, &mut *tx).await?,
    };
    announce_email_change(env, &link, &old_email, &mut tx).await?;
    tx.commit().await?;

    Ok(Ok(user))
}

async fn announce_email_change(
    env: &Env<'_>,
    link: &PendingEmailChange,
    old_email: &str,
    tx: &mut PgConnection,
) -> topcoat::Result<()> {
    let notice = SendEmail(email_changed_email(old_email, &link.new_email));
    enqueue(&notice, &mut *tx).await?;
    let source = EventSource::email_link(link.user_id);
    let kind = AccountEventKind::EmailChanged;
    record_event(env, &source, kind, json!({}), &mut *tx).await?;
    crate::billing::follow_email_change(link.user_id, &mut *tx).await?;
    crate::deliverability::follow_email_change(env, link.user_id, &mut *tx).await?;
    Ok(())
}

async fn switch_email(
    link: &PendingEmailChange,
    tx: &mut PgConnection,
) -> Result<Option<(String, User)>, sqlx::Error> {
    let Some(before) = query_get_user_by_id(link.user_id, &mut *tx).await? else {
        return Ok(None);
    };
    let Some(user) = query_update_user_email(link.user_id, &link.new_email, &mut *tx).await? else {
        return Ok(None);
    };
    query_delete_user_tokens(link.user_id, PURPOSE, &mut *tx).await?;
    query_delete_user_tokens(link.user_id, TokenPurpose::PasswordReset, &mut *tx).await?;
    Ok(Some((before.email, user)))
}
