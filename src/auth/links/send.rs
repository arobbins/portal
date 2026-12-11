use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;

use crate::auth::emails::{email_change_email, password_reset_email, register_verification_email};
use crate::auth::queries::{NewUserToken, query_delete_user_tokens, query_insert_user_token};
use crate::auth::token_purpose::TokenPurpose;
use crate::env::App;
use crate::ids::UserId;
use crate::jobs::{Job, JobError};
use crate::mail::Email;
use crate::secret::{hash_secret, random_base62};
use crate::user::model::{AccountStatus, User};
use crate::user::queries::{query_get_user_by_id, query_lock_user};

const LINK_TOKEN_LENGTH: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendLinkEmail {
    pub user_id: UserId,
    pub purpose: TokenPurpose,
    pub to: String,
    pub payload: Option<String>,
    pub session_version: i32,
}

impl Job for SendLinkEmail {
    const KIND: &'static str = "send_link_email";

    async fn run(self, app: &App) -> Result<(), JobError> {
        let Some(email) = self.mint(app).await? else {
            return Ok(());
        };
        app.config.mailer.send(&email).await.map_err(JobError::new)
    }
}

impl SendLinkEmail {
    async fn mint(&self, app: &App) -> Result<Option<Email>, sqlx::Error> {
        let mut tx = app.db.begin().await?;
        if !query_lock_user(self.user_id, &mut *tx).await? {
            return Ok(None);
        }
        let user = query_get_user_by_id(self.user_id, &mut *tx).await?;
        if !user.is_some_and(|user| self.still_wanted(&user)) {
            return Ok(None);
        }
        let token = self.replace_token(app.clock.now(), &mut tx).await?;
        tx.commit().await?;
        let url = self.purpose.url(&app.config, &token);
        Ok(Some(self.email(&url)))
    }

    fn still_wanted(&self, user: &User) -> bool {
        let status_fits = match user.status() {
            AccountStatus::Active { .. } => self.purpose != TokenPurpose::EmailVerification,
            AccountStatus::AwaitingPassword => self.purpose == TokenPurpose::EmailVerification,
            AccountStatus::Disabled { .. } => false,
        };
        status_fits && user.session_version == self.session_version
    }

    async fn replace_token(
        &self,
        now: OffsetDateTime,
        tx: &mut PgConnection,
    ) -> Result<String, sqlx::Error> {
        query_delete_user_tokens(self.user_id, self.purpose, &mut *tx).await?;
        let raw = random_base62(LINK_TOKEN_LENGTH);
        let token = NewUserToken {
            user_id: self.user_id,
            purpose: self.purpose,
            token_hash: &hash_secret(&raw),
            payload: self.payload.as_deref(),
            expires_at: now + self.purpose.lifetime(),
        };
        query_insert_user_token(&token, &mut *tx).await?;
        Ok(raw)
    }

    fn email(&self, url: &str) -> Email {
        match self.purpose {
            TokenPurpose::EmailVerification => register_verification_email(&self.to, url),
            TokenPurpose::PasswordReset => password_reset_email(&self.to, url),
            TokenPurpose::EmailChange => email_change_email(&self.to, url),
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub async fn send_link_emails(app: &App) {
    use crate::jobs::{enqueue, take_queued};
    use crate::mail::SendEmail;

    for job in take_queued::<SendLinkEmail>(&app.db).await {
        if let Some(email) = job.mint(app).await.unwrap() {
            enqueue(&SendEmail(email), &app.db).await.unwrap();
        }
    }
}
