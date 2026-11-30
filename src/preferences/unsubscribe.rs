use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use sqlx::PgExecutor;

use super::notifications::NotificationTopic;
use super::queries::{query_get_email_link_key, query_get_email_link_key_by_public_id};
use crate::ids::UserId;
use crate::routes::UNSUBSCRIBE_PATH;
use crate::secret::PublicIdKind;
use crate::user::model::User;

const MAX_TOKEN_LENGTH: usize = 128;

pub struct LinkTarget {
    pub user_id: UserId,
    pub topic: NotificationTopic,
}

pub async fn unsubscribe_path(
    user: &User,
    topic: NotificationTopic,
    db: impl PgExecutor<'_>,
) -> Result<String, sqlx::Error> {
    let key = query_get_email_link_key(user.id, db).await?;
    let signature = URL_SAFE_NO_PAD.encode(
        signature_of(&key, &user.public_id, topic)
            .finalize()
            .into_bytes(),
    );
    Ok(format!(
        "{UNSUBSCRIBE_PATH}/{}.{}.{signature}",
        user.public_id,
        topic.slug()
    ))
}

pub async fn verify_link(
    token: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<LinkTarget>, sqlx::Error> {
    let Some((public_id, topic, signature)) = split(token) else {
        return Ok(None);
    };
    let Some(found) = query_get_email_link_key_by_public_id(public_id, db).await? else {
        return Ok(None);
    };
    let valid = signature_of(&found.signing_key, public_id, topic)
        .verify_slice(&signature)
        .is_ok();
    Ok(valid.then_some(LinkTarget {
        user_id: found.user_id,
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
fn signature_of(key: &uuid::Uuid, public_id: &str, topic: NotificationTopic) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("any key length works");
    mac.update(b"unsubscribe\0");
    mac.update(public_id.as_bytes());
    mac.update(b"\0");
    mac.update(topic.slug().as_bytes());
    mac
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user::testing::active_user;
    use sqlx::PgPool;

    fn token_of(path: &str) -> &str {
        path.rsplit('/').next().unwrap()
    }

    #[sqlx::test]
    async fn a_link_names_one_account_and_topic_and_any_change_breaks_it(db: PgPool) {
        let user = active_user("links@example.test", &db).await;
        let other = active_user("other-links@example.test", &db).await;
        let topic = NotificationTopic::SignInAlerts;
        let path = unsubscribe_path(&user, topic, &db).await.unwrap();
        let token = token_of(&path);

        assert_eq!(path, unsubscribe_path(&user, topic, &db).await.unwrap());
        assert!(!path.contains("links@example.test"));
        let target = verify_link(token, &db).await.unwrap().unwrap();
        assert_eq!(target.user_id, user.id);
        assert_eq!(target.topic, topic);

        let other_path = unsubscribe_path(&other, topic, &db).await.unwrap();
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
            assert!(verify_link(bad, &db).await.unwrap().is_none(), "{bad}");
        }
    }
}
