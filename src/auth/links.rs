use sqlx::PgConnection;
use time::{Duration, OffsetDateTime};
use topcoat::router::StatusCode;

use crate::action::ProblemSpec;
use crate::auth::emails::register_verification_email;
use crate::auth::handoff::Handoff;
use crate::auth::queries::{
    NewUserToken, query_delete_all_user_tokens, query_delete_expired_user_tokens,
    query_delete_user_tokens, query_insert_user_token,
};
use crate::config::Config;
use crate::env::App;
use crate::ids::UserId;
use crate::jobs::enqueue;
use crate::mail::{Email, SendEmail};
use crate::secret::{hash_secret, random_base62};
use crate::user::queries::{
    query_delete_abandoned_signups, query_lock_abandoned_signups, query_lock_user,
};

const LINK_TOKEN_LENGTH: usize = 32;
const ABANDONED_SIGN_UP_AGE: Duration = Duration::days(7);

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum TokenPurpose {
    EmailVerification,
    PasswordReset,
    EmailChange,
}

impl TokenPurpose {
    pub const ALL: [Self; 3] = [
        Self::EmailVerification,
        Self::PasswordReset,
        Self::EmailChange,
    ];

    pub fn as_str(self) -> &'static str {
        self.into()
    }

    pub fn lifetime(self) -> Duration {
        match self {
            Self::EmailVerification | Self::EmailChange => Duration::hours(24),
            Self::PasswordReset => Duration::hours(1),
        }
    }

    pub fn lifetime_text(self) -> &'static str {
        match self {
            Self::EmailVerification | Self::EmailChange => "24 hours",
            Self::PasswordReset => "1 hour",
        }
    }

    pub fn path(self, token: &str) -> String {
        match self {
            Self::EmailVerification => format!("/verify-email/{token}"),
            Self::PasswordReset => format!("/reset-password/{token}"),
            Self::EmailChange => format!("/confirm-email/{token}"),
        }
    }

    pub fn url(self, config: &Config, token: &str) -> String {
        config.url(&self.path(token))
    }
}

pub fn expired_link() -> ProblemSpec {
    ProblemSpec::new(
        "link_expired",
        "This link is invalid or has already been used.",
    )
    .with_status(StatusCode::BAD_REQUEST)
}

pub struct NewLink<'a> {
    pub user_id: UserId,
    pub purpose: TokenPurpose,
    pub payload: Option<&'a str>,
    pub email: &'a (dyn Fn(&str) -> Email + Sync),
}

pub async fn email_user_link(app: &App, link: NewLink<'_>) -> Result<(), sqlx::Error> {
    let mut tx = app.db.begin().await?;
    email_user_link_in(app, link, &mut tx).await?;
    tx.commit().await
}

async fn email_user_link_in(
    app: &App,
    link: NewLink<'_>,
    tx: &mut PgConnection,
) -> Result<(), sqlx::Error> {
    let token = replace_user_token(app.clock.now(), &link, &mut *tx).await?;
    let url = link.purpose.url(&app.config, &token);
    enqueue(&SendEmail((link.email)(&url)), &mut *tx).await
}

pub async fn queue_verification_link(
    app: &App,
    user_id: UserId,
    email: &str,
    tx: &mut PgConnection,
) -> Result<(), sqlx::Error> {
    let link = NewLink {
        user_id,
        purpose: TokenPurpose::EmailVerification,
        payload: None,
        email: &|url| register_verification_email(email, url),
    };
    email_user_link_in(app, link, tx).await
}

pub async fn send_verification_link(
    app: &App,
    user_id: UserId,
    email: &str,
) -> Result<(), sqlx::Error> {
    send_verification_link_for(app, user_id, email, None).await
}

pub async fn send_verification_link_for(
    app: &App,
    user_id: UserId,
    email: &str,
    handoff: Option<&Handoff>,
) -> Result<(), sqlx::Error> {
    email_user_link(
        app,
        NewLink {
            user_id,
            purpose: TokenPurpose::EmailVerification,
            payload: handoff.map(Handoff::value),
            email: &|url| register_verification_email(email, url),
        },
    )
    .await
}

pub async fn delete_every_link(user_id: UserId, tx: &mut PgConnection) -> Result<(), sqlx::Error> {
    query_delete_all_user_tokens(user_id, &mut *tx).await
}

pub async fn cancel_email_change(
    user_id: UserId,
    tx: &mut PgConnection,
) -> Result<(), sqlx::Error> {
    query_delete_user_tokens(user_id, TokenPurpose::EmailChange, &mut *tx).await
}

pub async fn delete_stale_sign_ups(app: &App) -> Result<(u64, u64), sqlx::Error> {
    let links = query_delete_expired_user_tokens(app.clock.now(), &app.db).await?;
    let cutoff = app.clock.now() - ABANDONED_SIGN_UP_AGE;
    let mut tx = app.db.begin().await?;
    let candidates = query_lock_abandoned_signups(cutoff, app.clock.now(), &mut *tx).await?;
    let sign_ups = query_delete_abandoned_signups(&candidates, app.clock.now(), &mut *tx).await?;
    tx.commit().await?;
    Ok((links, sign_ups))
}

async fn replace_user_token(
    now: OffsetDateTime,
    link: &NewLink<'_>,
    db: &mut PgConnection,
) -> Result<String, sqlx::Error> {
    query_lock_user(link.user_id, &mut *db).await?;
    query_delete_user_tokens(link.user_id, link.purpose, &mut *db).await?;
    let raw = random_base62(LINK_TOKEN_LENGTH);
    let token = NewUserToken {
        user_id: link.user_id,
        purpose: link.purpose,
        token_hash: &hash_secret(&raw),
        payload: link.payload,
        expires_at: now + link.purpose.lifetime(),
    };
    query_insert_user_token(&token, &mut *db).await?;

    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user::queries::{NewUser, query_get_user_by_id, query_insert_user};
    use crate::user::testing::activate;
    use sqlx::PgPool;

    async fn insert_user(email: &str, days_old: i64, db: &PgPool) -> UserId {
        let new_user = NewUser {
            name: "Tester",
            email,
        };
        let user_id = query_insert_user(&new_user, db).await.unwrap().unwrap();
        sqlx::query!(
            "UPDATE users SET created_at = now() - make_interval(days => $1) WHERE id = $2",
            days_old as i32,
            user_id.get(),
        )
        .execute(db)
        .await
        .unwrap();
        user_id
    }

    async fn insert_token(user_id: UserId, hash: &str, expired: bool, db: &PgPool) {
        let token = NewUserToken {
            user_id,
            purpose: TokenPurpose::EmailVerification,
            token_hash: hash,
            payload: None,
            expires_at: time::OffsetDateTime::now_utc() + time::Duration::hours(1),
        };
        query_insert_user_token(&token, db).await.unwrap();
        if expired {
            sqlx::query!(
                "UPDATE user_tokens SET expires_at = now() - interval '1 hour' WHERE token_hash = $1",
                hash,
            )
            .execute(db)
            .await
            .unwrap();
        }
    }

    async fn exists(user_id: UserId, db: &PgPool) -> bool {
        query_get_user_by_id(user_id, db).await.unwrap().is_some()
    }

    async fn token_count(db: &PgPool) -> i64 {
        sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM user_tokens"#)
            .fetch_one(db)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn removes_expired_tokens_and_abandoned_sign_ups(db: PgPool) {
        let abandoned = insert_user("abandoned@example.test", 8, &db).await;
        insert_token(abandoned, "expired-hash", true, &db).await;

        let still_has_a_link = insert_user("waiting@example.test", 8, &db).await;
        insert_token(still_has_a_link, "valid-hash", false, &db).await;

        let recent = insert_user("recent@example.test", 1, &db).await;

        let active = insert_user("active@example.test", 30, &db).await;
        activate(active, &db).await;

        delete_stale_sign_ups(&App::for_tests(db.clone()))
            .await
            .unwrap();

        assert!(!exists(abandoned, &db).await);
        assert!(exists(still_has_a_link, &db).await);
        assert!(exists(recent, &db).await);
        assert!(exists(active, &db).await);
        assert_eq!(token_count(&db).await, 1);
    }

    #[sqlx::test]
    async fn cleanup_skips_a_sign_up_that_is_being_sent_a_fresh_link(db: PgPool) {
        let app = App::for_tests(db.clone());
        let pending = insert_user("pending@example.test", 8, &db).await;
        let mut sending = db.begin().await.unwrap();
        query_lock_user(pending, &mut *sending).await.unwrap();

        let cleanup = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            delete_stale_sign_ups(&app),
        )
        .await
        .expect("cleanup waited for the link being sent")
        .unwrap();

        assert_eq!(cleanup.1, 0);
        insert_token(pending, "fresh-hash", false, &db).await;
        sending.commit().await.unwrap();
        delete_stale_sign_ups(&app).await.unwrap();
        assert!(exists(pending, &db).await);
    }

    #[test]
    fn link_paths_carry_the_token() {
        assert_eq!(
            TokenPurpose::EmailVerification.path("abc"),
            "/verify-email/abc"
        );
        assert_eq!(
            TokenPurpose::PasswordReset.path("abc"),
            "/reset-password/abc"
        );
        assert_eq!(TokenPurpose::EmailChange.path("abc"), "/confirm-email/abc");
    }

    #[test]
    fn the_lifetime_text_matches_the_lifetime() {
        for purpose in TokenPurpose::ALL {
            let hours = purpose.lifetime().whole_hours();
            let unit = if hours == 1 { "hour" } else { "hours" };
            assert_eq!(purpose.lifetime_text(), format!("{hours} {unit}"));
        }
    }
}
