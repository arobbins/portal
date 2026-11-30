use sqlx::PgPool;

use super::*;
use crate::env::App;
use crate::preferences::unsubscribe::unsubscribe_path;
use crate::user::model::User;
use crate::user::testing::active_user;

async fn link_events(db: &PgPool, user: &User) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM account_events WHERE user_id = $1 AND kind = 'notifications_updated' AND channel = 'email_link'"#,
        user.id.get()
    )
    .fetch_one(db)
    .await
    .unwrap()
}

async fn off_notices(db: &PgPool, user: &User) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM jobs WHERE kind = 'send_email' AND payload->>'to' = $1 AND payload->>'subject' = 'Sign-in alerts were turned off'"#,
        user.email
    )
    .fetch_one(db)
    .await
    .unwrap()
}

fn token_for(app: &App, user: &User) -> String {
    let path = unsubscribe_path(
        &app.config.app_secret,
        user,
        NotificationTopic::SignInAlerts,
    );
    path.rsplit('/').next().unwrap().to_string()
}

async fn alerts_on(user: &User, db: &PgPool) -> bool {
    wants(user.id, NotificationTopic::SignInAlerts, db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn the_link_turns_alerts_off_and_on_and_only_real_changes_count(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("unsub@example.test", &db).await;
    let token = token_for(&app, &user);

    let shown = check_unsubscribe_link(&env, &token).await.unwrap().unwrap();
    assert!(shown.on);
    assert!(alerts_on(&user, &db).await);
    for _ in 0..2 {
        let off = set_topic_from_link(&env, &token, false)
            .await
            .unwrap()
            .unwrap();
        assert!(!off.on);
    }
    assert!(!alerts_on(&user, &db).await);
    assert_eq!(link_events(&db, &user).await, 1);
    assert_eq!(off_notices(&db, &user).await, 1);

    set_topic_from_link(&env, &token, true)
        .await
        .unwrap()
        .unwrap();
    assert!(alerts_on(&user, &db).await);
    assert_eq!(link_events(&db, &user).await, 2);
    assert_eq!(off_notices(&db, &user).await, 1);
}

#[sqlx::test]
async fn a_tampered_link_is_refused_and_changes_nothing(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("tampered@example.test", &db).await;
    let token = format!("{}x", token_for(&app, &user));

    let checked = check_unsubscribe_link(&env, &token).await.unwrap();
    let changed = set_topic_from_link(&env, &token, false).await.unwrap();

    assert_eq!(checked, Err(UnsubscribeProblem::InvalidLink));
    assert_eq!(changed, Err(UnsubscribeProblem::InvalidLink));
    assert_eq!(UnsubscribeProblem::InvalidLink.spec().status.as_u16(), 400);
    assert!(alerts_on(&user, &db).await);
    assert_eq!(link_events(&db, &user).await, 0);
}
