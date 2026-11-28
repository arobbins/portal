use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{EMAIL_FIELD, INVALID_EMAIL};
use crate::action::{ActionProblem, Outcome, ProblemSpec, TooManyAttempts, fail};
use crate::auth::emails::password_reset_email;
use crate::auth::links::{NewLink, TokenPurpose, email_user_link, send_verification_link};
use crate::env::{App, Env};
use crate::jobs::{Job, JobError, enqueue};
use crate::user::model::AccountStatus;
use crate::user::queries::query_get_user_by_email;
use crate::utils::parse_email;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "Ask for a password reset link.")]
pub struct RequestPasswordReset {
    #[schemars(description = "The account's email address.")]
    pub email: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetRequestProblem {
    InvalidEmail,
    TooManyAttempts,
}

impl ActionProblem for ResetRequestProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::InvalidEmail => {
                ProblemSpec::new("invalid_email", INVALID_EMAIL).on_field(EMAIL_FIELD)
            }
            Self::TooManyAttempts => TooManyAttempts.spec(),
        }
    }
}

pub async fn request_password_reset(
    env: &Env<'_>,
    input: &RequestPasswordReset,
) -> Outcome<(), ResetRequestProblem> {
    if !env.limits().allow_email_request(env.ip).await? {
        return fail(ResetRequestProblem::TooManyAttempts);
    }
    let Some(email) = parse_email(&input.email) else {
        return fail(ResetRequestProblem::InvalidEmail);
    };
    if !env.limits().allow_email_to(&email).await? {
        tracing::warn!("password reset email skipped: too many emails to this address");
        return Ok(Ok(()));
    }

    enqueue(&PasswordResetJob { email }, env.db()).await?;
    Ok(Ok(()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordResetJob {
    pub email: String,
}

impl Job for PasswordResetJob {
    const KIND: &'static str = "send_password_reset";

    async fn run(self, app: &App) -> Result<(), JobError> {
        let Some(user) = query_get_user_by_email(&self.email, &app.db).await? else {
            return Ok(());
        };
        match user.status() {
            AccountStatus::Active { .. } => {
                let link = NewLink {
                    user_id: user.id,
                    purpose: TokenPurpose::PasswordReset,
                    payload: None,
                    email: &|url| password_reset_email(&user.email, url),
                };
                Ok(email_user_link(app, link).await?)
            }
            AccountStatus::AwaitingPassword => {
                Ok(send_verification_link(app, user.id, &user.email).await?)
            }
            AccountStatus::Disabled { .. } => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;

    fn reset_for(email: &str) -> RequestPasswordReset {
        RequestPasswordReset {
            email: email.to_string(),
        }
    }

    async fn queued(db: &PgPool) -> i64 {
        sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM jobs"#)
            .fetch_one(db)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn a_reset_request_needs_a_real_email_address(db: PgPool) {
        let app = App::for_tests(db.clone());
        let env = app.env(None);

        let outcome = request_password_reset(&env, &reset_for("not-an-email"))
            .await
            .unwrap();

        assert_eq!(outcome, Err(ResetRequestProblem::InvalidEmail));
        assert_eq!(queued(&db).await, 0);
    }

    #[sqlx::test]
    async fn reset_requests_are_limited_to_five_per_ip_every_ten_minutes(db: PgPool) {
        let app = App::for_tests(db.clone());
        let env = app.env("203.0.113.11".parse().ok());
        for index in 0..5 {
            let input = reset_for(&format!("person-{index}@example.test"));
            let accepted = request_password_reset(&env, &input).await.unwrap();
            assert_eq!(accepted, Ok(()));
        }

        let refused = request_password_reset(&env, &reset_for("sixth@example.test"))
            .await
            .unwrap();

        assert_eq!(refused, Err(ResetRequestProblem::TooManyAttempts));
        assert_eq!(queued(&db).await, 5);
        let neighbour = app.env("203.0.113.12".parse().ok());
        let accepted = request_password_reset(&neighbour, &reset_for("sixth@example.test")).await;
        assert_eq!(accepted.unwrap(), Ok(()));
    }
}
