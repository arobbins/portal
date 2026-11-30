use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use sqlx::PgExecutor;

use super::notifications::NotificationTopic;
use crate::config::AppSecret;
use crate::ids::UserId;
use crate::routes::UNSUBSCRIBE_PATH;
use crate::secret::PublicIdKind;
use crate::user::model::User;
use crate::user::queries::query_get_user_by_public_id;

const MAX_TOKEN_LENGTH: usize = 128;

pub struct LinkTarget {
    pub user_id: UserId,
    pub topic: NotificationTopic,
}

pub fn unsubscribe_path(secret: &AppSecret, user: &User, topic: NotificationTopic) -> String {
    let signature = signature_of(secret, &user.public_id, topic)
        .finalize()
        .into_bytes();
    format!(
        "{UNSUBSCRIBE_PATH}/{}.{}.{}",
        user.public_id,
        topic.slug(),
        URL_SAFE_NO_PAD.encode(signature)
    )
}

pub async fn verify_link(
    secret: &AppSecret,
    token: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<LinkTarget>, sqlx::Error> {
    let Some((public_id, topic, signature)) = split(token) else {
        return Ok(None);
    };
    let signed = signature_of(secret, public_id, topic)
        .verify_slice(&signature)
        .is_ok();
    if !signed {
        return Ok(None);
    }
    let user = query_get_user_by_public_id(public_id, db).await?;
    Ok(user.map(|user| LinkTarget {
        user_id: user.id,
        topic,
    }))
}

fn split(token: &str) -> Option<(&str, NotificationTopic, Vec<u8>)> {
    if token.len() > MAX_TOKEN_LENGTH {
        return None;
    }
    let mut parts = token.split('.');
    let (public_id, topic, signature) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !PublicIdKind::User.is_valid(public_id) {
        return None;
    }
    let topic = NotificationTopic::from_slug(topic)?;
    let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
    Some((public_id, topic, signature))
}

#[expect(clippy::expect_used, reason = "HMAC takes a key of any length")]
fn signature_of(secret: &AppSecret, public_id: &str, topic: NotificationTopic) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("any key length works");
    mac.update(b"unsubscribe\0");
    mac.update(public_id.as_bytes());
    mac.update(b"\0");
    mac.update(topic.slug().as_bytes());
    mac
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::user::testing::active_user;
    use sqlx::PgPool;

    fn token_of(path: &str) -> &str {
        path.rsplit('/').next().unwrap()
    }

    #[sqlx::test]
    async fn a_link_names_one_account_and_topic_and_any_change_breaks_it(db: PgPool) {
        let secret = Config::for_tests().app_secret;
        let user = active_user("links@example.test", &db).await;
        let other = active_user("other-links@example.test", &db).await;
        let topic = NotificationTopic::SignInAlerts;
        let path = unsubscribe_path(&secret, &user, topic);
        let token = token_of(&path);

        assert_eq!(path, unsubscribe_path(&secret, &user, topic));
        assert!(!path.contains("links@example.test"));
        let target = verify_link(&secret, token, &db).await.unwrap().unwrap();
        assert_eq!(target.user_id, user.id);
        assert_eq!(target.topic, topic);

        let other_path = unsubscribe_path(&secret, &other, topic);
        let (_, other_signature) = token_of(&other_path).rsplit_once('.').unwrap();
        let (prefix, _) = token.rsplit_once('.').unwrap();
        let swapped = format!("{prefix}.{other_signature}");
        let renamed = token.replacen(&user.public_id, &other.public_id, 1);
        let mut flipped = token.to_string();
        let last = flipped.pop().unwrap();
        flipped.push(if last == 'A' { 'B' } else { 'A' });
        for bad in [
            swapped.as_str(),
            renamed.as_str(),
            flipped.as_str(),
            "",
            "nonsense",
            &format!("{token}.extra"),
            &token.replace("sign-in-alerts", "newsletters"),
        ] {
            assert!(
                verify_link(&secret, bad, &db).await.unwrap().is_none(),
                "{bad}"
            );
        }
    }

    #[sqlx::test]
    async fn another_secret_or_a_deleted_account_makes_the_link_invalid(db: PgPool) {
        let secret = Config::for_tests().app_secret;
        let other_secret = Config::from_lookup(|key| match key {
            "APP_BASE_URL" => Some("http://localhost".to_string()),
            "MAIL_TRANSPORT" => Some("log".to_string()),
            "APP_SECRET" => Some("a-different-secret-that-is-long-enough-xyz".to_string()),
            _ => None,
        })
        .unwrap()
        .app_secret;
        let user = active_user("gone@example.test", &db).await;
        let path = unsubscribe_path(&secret, &user, NotificationTopic::SignInAlerts);

        assert!(
            verify_link(&other_secret, token_of(&path), &db)
                .await
                .unwrap()
                .is_none()
        );
        sqlx::query!("DELETE FROM users WHERE id = $1", user.id.get())
            .execute(&db)
            .await
            .unwrap();
        assert!(
            verify_link(&secret, token_of(&path), &db)
                .await
                .unwrap()
                .is_none()
        );
    }
}
