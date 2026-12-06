use schemars::JsonSchema;
use serde::Deserialize;
use topcoat::router::StatusCode;

use crate::action::{ActionProblem, Outcome, ProblemSpec, TooManyAttempts, fail};
use crate::auth::password::password_matches;
use crate::devices::known::browser_for;
use crate::email::parse_email;
use crate::env::Env;
use crate::two_factor::actions::needs_second_factor;
use crate::user::model::{AccountStatus, User};
use crate::user::queries::query_get_user_by_email;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "Sign in with an email and password.")]
pub struct SignIn {
    #[schemars(description = "The account's email address.")]
    pub email: String,
    #[schemars(description = "The account's password.")]
    pub password: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInProblem {
    InvalidCredentials,
    Disabled,
    TooManyAttempts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountDisabled;

impl ActionProblem for AccountDisabled {
    fn spec(self) -> ProblemSpec {
        ProblemSpec::new(
            "account_disabled",
            "This account has been disabled. Contact support if you think this is a mistake.",
        )
        .with_status(StatusCode::FORBIDDEN)
    }
}

impl ActionProblem for SignInProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::InvalidCredentials => {
                ProblemSpec::new("invalid_credentials", "Invalid email or password.")
            }
            Self::Disabled => AccountDisabled.spec(),
            Self::TooManyAttempts => TooManyAttempts.spec(),
        }
    }
}

#[derive(Debug)]
pub enum PasswordSignIn {
    SignedIn(User),
    NeedsCode(User),
}

pub async fn sign_in_with_password(
    env: &Env<'_>,
    input: &SignIn,
    known_device: Option<&str>,
) -> Outcome<PasswordSignIn, SignInProblem> {
    if !env.limits().allow_password_submission(env.ip).await? {
        return fail(SignInProblem::TooManyAttempts);
    }
    let Some(email) = parse_email(&input.email) else {
        return fail(SignInProblem::InvalidCredentials);
    };
    let browser = browser_for(env, &email, known_device).await?;
    if !env
        .limits()
        .take_login_attempt(&email, env.ip, browser)
        .await?
    {
        return fail(SignInProblem::TooManyAttempts);
    }

    match verified_user(env, &email, &input.password).await? {
        Some(user) => {
            env.limits().clear_failed_logins(&email, env.ip).await?;
            if matches!(user.status(), AccountStatus::Disabled { .. }) {
                return fail(SignInProblem::Disabled);
            }
            Ok(Ok(next_step(env, user).await?))
        }
        None => fail(SignInProblem::InvalidCredentials),
    }
}

async fn next_step(env: &Env<'_>, user: User) -> Result<PasswordSignIn, sqlx::Error> {
    if needs_second_factor(env, &user).await? {
        return Ok(PasswordSignIn::NeedsCode(user));
    }
    Ok(PasswordSignIn::SignedIn(user))
}

async fn verified_user(
    env: &Env<'_>,
    email: &str,
    password: &str,
) -> topcoat::Result<Option<User>> {
    let user = query_get_user_by_email(email, env.db()).await?;
    let hash = user.as_ref().and_then(|user| match user.status() {
        AccountStatus::Active { password_hash } => Some(password_hash),
        AccountStatus::Disabled { password_hash } => password_hash,
        AccountStatus::AwaitingPassword => None,
    });
    let matches = password_matches(hash, password).await?;

    Ok(user.filter(|_| matches))
}

#[cfg(test)]
mod tests;
