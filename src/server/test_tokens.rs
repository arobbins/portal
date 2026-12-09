use sqlx::PgPool;

use crate::api_tokens::testing::issue_token;
use crate::user::testing::active_user;

pub(super) async fn token(
    db: &PgPool,
    email: &str,
    scopes: &[&str],
    audience: &str,
) -> (String, String) {
    let user = active_user(email, db).await;
    let token = issue_token(user.id, scopes, time::Duration::days(1), db).await;
    sqlx::query!(
        "UPDATE api_tokens SET audience = $1 WHERE id = $2",
        audience,
        token.id.get()
    )
    .execute(db)
    .await
    .unwrap();
    (token.raw, token.public_id)
}
