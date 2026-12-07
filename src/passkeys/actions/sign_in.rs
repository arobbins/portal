use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use topcoat::{Error, router::StatusCode};
use webauthn_rs::prelude::{AuthenticationResult, Passkey, PublicKeyCredential};

use super::registration::CeremonyProblem;
use crate::action::{ActionProblem, Outcome, ProblemSpec, TooManyAttempts, fail};
use crate::auth::actions::AccountDisabled;
use crate::env::Env;
use crate::passkeys::queries::{query_get_passkey_by_credential, query_record_passkey_use};
use crate::passkeys::webauthn::{AUTHENTICATION_STATE, store_ceremony, take_ceremony};
use crate::user::model::{AccountStatus, User};
use crate::user::queries::query_get_user_by_webauthn_id;
use tower_sessions::Session;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "Start signing in with a passkey.")]
pub struct StartSignIn {
    #[serde(default)]
    #[schemars(description = "Whether the browser offers passkeys as autofill suggestions.")]
    pub conditional: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasskeySignInProblem {
    Ceremony(CeremonyProblem),
    UnknownPasskey,
    Disabled,
    TooManyAttempts,
}

impl ActionProblem for PasskeySignInProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::Ceremony(problem) => problem.spec(),
            Self::UnknownPasskey => ProblemSpec::new(
                "unknown_passkey",
                "That passkey isn't registered with this site anymore. Sign in another way.",
            )
            .with_status(StatusCode::BAD_REQUEST),
            Self::Disabled => AccountDisabled.spec(),
            Self::TooManyAttempts => TooManyAttempts.spec(),
        }
    }
}

pub async fn start_passkey_sign_in(
    env: &Env<'_>,
    session: &Session,
    input: &StartSignIn,
) -> Outcome<Value, TooManyAttempts> {
    if !env.limits().allow_passkey_challenge(env.ip).await? {
        return fail(TooManyAttempts);
    }
    let (mut options, state) = env
        .app
        .webauthn
        .start_discoverable_authentication()
        .map_err(|e| Error::msg(e.to_string()))?;
    if !input.conditional {
        options.mediation = None;
    }
    store_ceremony(session, AUTHENTICATION_STATE, state, env.now()).await?;

    Ok(Ok(
        json!({ "options": options, "origin": env.app.config.origin() }),
    ))
}

pub async fn finish_passkey_sign_in(
    env: &Env<'_>,
    session: &Session,
    credential: &PublicKeyCredential,
) -> Outcome<User, PasskeySignInProblem> {
    if !env.limits().allow_password_submission(env.ip).await? {
        return fail(PasskeySignInProblem::TooManyAttempts);
    }
    let Some(state) = take_ceremony(session, AUTHENTICATION_STATE, env.now()).await? else {
        return fail(PasskeySignInProblem::Ceremony(CeremonyProblem::Expired));
    };
    let webauthn = &env.app.webauthn;
    let Ok((webauthn_id, credential_id)) =
        webauthn.identify_discoverable_authentication(credential)
    else {
        return fail(PasskeySignInProblem::Ceremony(CeremonyProblem::NotVerified));
    };
    let Some((user, stored)) = registered_passkey(env, webauthn_id, credential_id).await? else {
        return fail(PasskeySignInProblem::UnknownPasskey);
    };

    let passkey: Passkey = stored.passkey.0;
    let Ok(result) = webauthn.finish_discoverable_authentication_v2(credential, state, &passkey)
    else {
        return fail(PasskeySignInProblem::Ceremony(CeremonyProblem::NotVerified));
    };
    if let Err(problem) = may_sign_in(&user) {
        return fail(problem);
    }
    record_passkey_use(env, stored.id, passkey, &result).await?;

    Ok(Ok(user))
}

pub(super) async fn record_passkey_use(
    env: &Env<'_>,
    id: i32,
    mut passkey: Passkey,
    result: &AuthenticationResult,
) -> Result<(), sqlx::Error> {
    passkey.update_credential(result);
    query_record_passkey_use(id, &passkey, result.backup_state(), env.now(), env.db()).await
}

fn may_sign_in(user: &User) -> Result<(), PasskeySignInProblem> {
    match user.status() {
        AccountStatus::Disabled { .. } => Err(PasskeySignInProblem::Disabled),
        AccountStatus::Active { .. } | AccountStatus::AwaitingPassword => Ok(()),
    }
}

async fn registered_passkey(
    env: &Env<'_>,
    webauthn_id: uuid::Uuid,
    credential_id: &[u8],
) -> Result<Option<(User, crate::passkeys::queries::Passkey)>, sqlx::Error> {
    let user = query_get_user_by_webauthn_id(webauthn_id, env.db())
        .await?
        .filter(|user| {
            matches!(
                user.status(),
                AccountStatus::Active { .. } | AccountStatus::Disabled { .. }
            )
        });
    let Some(user) = user else {
        return Ok(None);
    };
    let passkey = query_get_passkey_by_credential(user.id, credential_id, env.db()).await?;

    Ok(passkey.map(|passkey| (user, passkey)))
}

#[cfg(test)]
mod tests;
