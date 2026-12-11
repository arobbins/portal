use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgConnection;
use topcoat::router::StatusCode;

use super::change_password::after_password_change;
use crate::action::{ActionProblem, Outcome, ProblemSpec, TooManyAttempts, fail};
use crate::auth::links::expired_link;
use crate::auth::password::{
    MAX_PASSWORD_LENGTH, MIN_PASSWORD_LENGTH, PasswordProblem, check_new_password, hash_password,
};
use crate::auth::queries::{query_consume_user_token, query_delete_user_tokens};
use crate::auth::token_purpose::TokenPurpose;
use crate::devices::lifecycle::end_every_device;
use crate::env::Env;
use crate::ids::UserId;
use crate::passkeys::lifecycle::remove_every_passkey;
use crate::secret::hash_secret;
use crate::two_factor::actions::{second_factor_matches, wrong_code};
use crate::user::events::{AccountEventKind, EventSource, record_event};
use crate::user::model::User;
use crate::user::queries::{
    query_lock_user, query_set_password_and_verify_user, query_update_password,
};

mod lookup;

pub use lookup::{LinkState, link_is_valid, link_payload, link_state};
use lookup::{asks_for_code, link_holder};

pub const REMOVE_PASSKEYS_FIELD: &str = "remove_passkeys";

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "Choose a new password.")]
pub struct NewPassword {
    #[schemars(
        description = "The new password.",
        length(min = MIN_PASSWORD_LENGTH, max = MAX_PASSWORD_LENGTH)
    )]
    pub password: String,
    #[schemars(description = "The new password again.")]
    pub confirm_password: String,
    #[serde(default)]
    #[schemars(
        description = "A code from the authenticator app or a recovery code, when two-factor is on.",
        length(max = 32)
    )]
    pub code: String,
    #[serde(default, deserialize_with = "crate::utils::checkbox")]
    #[schemars(description = "On a password reset, also remove every passkey on the account.")]
    pub remove_passkeys: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkPasswordProblem {
    ExpiredLink,
    Password(PasswordProblem),
    WrongCode,
    TooManyCodeAttempts,
    TooManyAttempts,
}

impl ActionProblem for LinkPasswordProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::ExpiredLink => expired_link(),
            Self::Password(problem) => problem.spec(),
            Self::WrongCode => wrong_code(
                "That code didn't work, so this link has been used up. Request a new link to try again.",
            )
            .with_status(StatusCode::BAD_REQUEST),
            Self::TooManyCodeAttempts | Self::TooManyAttempts => TooManyAttempts.spec(),
        }
    }
}

struct Chosen<'a> {
    password_hash: &'a str,
    code: Option<&'a str>,
    remove_passkeys: bool,
}

pub async fn set_password_from_link(
    env: &Env<'_>,
    purpose: TokenPurpose,
    token: &str,
    input: &NewPassword,
) -> Outcome<User, LinkPasswordProblem> {
    if !env.limits().allow_password_submission(env.ip).await? {
        return fail(LinkPasswordProblem::TooManyAttempts);
    }
    let Some(holder) = link_holder(env, purpose, token).await? else {
        return fail(LinkPasswordProblem::ExpiredLink);
    };
    if let Err(problem) = check_new_password(&input.password, &input.confirm_password) {
        return fail(LinkPasswordProblem::Password(problem));
    }
    let needs_code = asks_for_code(env, purpose, &holder).await?;
    if !code_attempt_allowed(env, needs_code, &holder).await? {
        return fail(LinkPasswordProblem::TooManyCodeAttempts);
    }

    let password_hash = hash_password(&input.password).await?;
    let chosen = Chosen {
        password_hash: &password_hash,
        code: needs_code.then_some(input.code.as_str()),
        remove_passkeys: input.remove_passkeys,
    };
    let outcome = use_link(env, purpose, token, &holder, &chosen).await?;
    if needs_code && outcome.is_ok() {
        env.limits()
            .clear_failed_second_factors(&holder.email)
            .await?;
    }
    Ok(outcome)
}

async fn code_attempt_allowed(
    env: &Env<'_>,
    needs_code: bool,
    holder: &User,
) -> Result<bool, sqlx::Error> {
    Ok(!needs_code
        || env
            .limits()
            .take_second_factor_attempt(&holder.email)
            .await?)
}

async fn use_link(
    env: &Env<'_>,
    purpose: TokenPurpose,
    token: &str,
    holder: &User,
    chosen: &Chosen<'_>,
) -> Outcome<User, LinkPasswordProblem> {
    let mut tx = env.db().begin().await?;
    query_lock_user(holder.id, &mut *tx).await?;
    let Some(user_id) = consume_link(purpose, token, env.now(), &mut tx).await? else {
        return fail(LinkPasswordProblem::ExpiredLink);
    };
    if let Some(code) = chosen.code
        && !second_factor_matches(env, holder, code, &mut tx).await?
    {
        tx.commit().await?;
        return fail(LinkPasswordProblem::WrongCode);
    }
    let applied = apply_password(env, purpose, user_id, chosen, &mut tx).await?;
    tx.commit().await?;
    match applied {
        Some(user) => Ok(Ok(user)),
        None => fail(LinkPasswordProblem::ExpiredLink),
    }
}

async fn consume_link(
    purpose: TokenPurpose,
    token: &str,
    now: time::OffsetDateTime,
    tx: &mut PgConnection,
) -> Result<Option<UserId>, sqlx::Error> {
    let Some(link) = query_consume_user_token(purpose, &hash_secret(token), now, &mut *tx).await?
    else {
        return Ok(None);
    };
    query_delete_user_tokens(link.user_id, purpose, &mut *tx).await?;
    Ok(Some(link.user_id))
}

async fn apply_password(
    env: &Env<'_>,
    purpose: TokenPurpose,
    user_id: UserId,
    chosen: &Chosen<'_>,
    tx: &mut PgConnection,
) -> topcoat::Result<Option<User>> {
    let source = EventSource::email_link(user_id);
    let password_hash = chosen.password_hash;
    match purpose {
        TokenPurpose::EmailVerification => {
            let Some(user) =
                query_set_password_and_verify_user(user_id, password_hash, env.now(), &mut *tx)
                    .await?
            else {
                return Ok(None);
            };
            record_event(
                env,
                &source,
                AccountEventKind::EmailVerified,
                json!({}),
                &mut *tx,
            )
            .await?;
            Ok(Some(user))
        }
        TokenPurpose::PasswordReset => reset_password(env, user_id, chosen, tx).await,
        TokenPurpose::EmailChange => Ok(None),
    }
}

async fn reset_password(
    env: &Env<'_>,
    user_id: UserId,
    chosen: &Chosen<'_>,
    tx: &mut PgConnection,
) -> topcoat::Result<Option<User>> {
    let Some(user) = query_update_password(user_id, chosen.password_hash, &mut *tx).await? else {
        return Ok(None);
    };
    end_every_device(user_id, &mut *tx).await?;
    let source = EventSource::email_link(user_id);
    let kind = AccountEventKind::PasswordReset;
    after_password_change(env, &source, kind, &user, tx).await?;
    if chosen.remove_passkeys {
        remove_every_passkey(env, &source, &user, tx).await?;
    }
    Ok(Some(user))
}

#[cfg(test)]
mod tests;
