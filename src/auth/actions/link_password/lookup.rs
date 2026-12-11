use crate::auth::queries::query_get_valid_user_token;
use crate::auth::token_purpose::TokenPurpose;
use crate::env::Env;
use crate::passkeys::lifecycle::passkey_names;
use crate::secret::hash_secret;
use crate::two_factor::actions::needs_second_factor;
use crate::user::model::User;
use crate::user::queries::query_get_user_by_id;

pub async fn link_is_valid(
    env: &Env<'_>,
    purpose: TokenPurpose,
    token: &str,
) -> topcoat::Result<bool> {
    let link =
        query_get_valid_user_token(purpose, &hash_secret(token), env.now(), env.db()).await?;
    Ok(link.is_some())
}

pub async fn link_payload(
    env: &Env<'_>,
    purpose: TokenPurpose,
    token: &str,
) -> topcoat::Result<Option<String>> {
    let link =
        query_get_valid_user_token(purpose, &hash_secret(token), env.now(), env.db()).await?;
    Ok(link.and_then(|link| link.payload))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkState {
    Invalid,
    Valid {
        asks_code: bool,
        passkeys: Vec<String>,
    },
}

pub async fn link_state(
    env: &Env<'_>,
    purpose: TokenPurpose,
    token: &str,
) -> topcoat::Result<LinkState> {
    match link_holder(env, purpose, token).await? {
        Some(holder) => Ok(LinkState::Valid {
            asks_code: asks_for_code(env, purpose, &holder).await?,
            passkeys: removable_passkeys(env, purpose, &holder).await?,
        }),
        None => Ok(LinkState::Invalid),
    }
}

pub(super) async fn link_holder(
    env: &Env<'_>,
    purpose: TokenPurpose,
    token: &str,
) -> Result<Option<User>, sqlx::Error> {
    let link =
        query_get_valid_user_token(purpose, &hash_secret(token), env.now(), env.db()).await?;
    match link {
        Some(link) => query_get_user_by_id(link.user_id, env.db()).await,
        None => Ok(None),
    }
}

pub(super) async fn asks_for_code(
    env: &Env<'_>,
    purpose: TokenPurpose,
    holder: &User,
) -> Result<bool, sqlx::Error> {
    if purpose != TokenPurpose::PasswordReset {
        return Ok(false);
    }
    needs_second_factor(env, holder).await
}

async fn removable_passkeys(
    env: &Env<'_>,
    purpose: TokenPurpose,
    holder: &User,
) -> Result<Vec<String>, sqlx::Error> {
    if purpose != TokenPurpose::PasswordReset {
        return Ok(Vec::new());
    }
    passkey_names(holder.id, env.db()).await
}
