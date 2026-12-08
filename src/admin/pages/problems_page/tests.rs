use axum::body::to_bytes;
use axum::http::StatusCode;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use super::{CAPTION, EMPTY};
use crate::env::App;
use crate::routes::{ADMIN_CONFIRM_PATH, ADMIN_PROBLEMS_PATH};
use crate::state_machines::testing::{Browser, assets};
use crate::time_zone::Zone;
use crate::user::testing::{TEST_PASSWORD, active_user, make_admin};

const ZONE: &str = "Asia/Tokyo";

async fn unlocked_admin(app: &App, email: &str) -> Browser {
    active_user(email, &app.db).await;
    make_admin(email, &app.db).await;
    let mut browser = Browser::new(app, &assets(), [10, 40, 0, 1]);
    assert!(browser.sign_in(email, TEST_PASSWORD).await);
    let unlock = format!("current_password={TEST_PASSWORD}");
    let confirmed = browser.post(ADMIN_CONFIRM_PATH, &unlock).await;
    assert_eq!(confirmed.status(), StatusCode::SEE_OTHER);
    browser
}

async fn problems_html(browser: &mut Browser) -> String {
    let response = browser.get(ADMIN_PROBLEMS_PATH).await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

async fn seen(db: &PgPool, endpoint: &str, code: &str, at: OffsetDateTime) {
    let user = active_user(&format!("{code}@example.test"), db).await;
    sqlx::query!(
        "INSERT INTO api_problem_counts (endpoint, code, field, user_id, client, count, first_seen_at, last_seen_at)
         VALUES ($1, $2, '', $3, 'tok_00000000000000000000', 1, $4, $4)",
        endpoint,
        code,
        user.id.get(),
        at,
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
async fn with_no_open_problems_the_page_says_so(db: PgPool) {
    let app = App::for_tests(db);
    let mut admin = unlocked_admin(&app, "empty-admin@example.test").await;

    let html = problems_html(&mut admin).await;

    assert!(html.contains(CAPTION));
    assert!(html.contains(EMPTY));
}

#[sqlx::test]
async fn the_most_recently_seen_problem_comes_first_in_the_admins_time_zone(db: PgPool) {
    let app = App::for_tests(db.clone());
    let mut admin = unlocked_admin(&app, "zone-admin@example.test").await;
    sqlx::query!(
        "UPDATE users SET time_zone = $1 WHERE email = 'zone-admin@example.test'",
        ZONE
    )
    .execute(&db)
    .await
    .unwrap();
    let older = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
    let newer = older + Duration::hours(1);
    seen(&db, "update-profile", "invalid_json", older).await;
    seen(&db, "send-feedback", "unknown_problem_code", newer).await;

    let html = problems_html(&mut admin).await;

    let position = |text: &str| html.find(text).unwrap();
    assert!(position("unknown_problem_code") < position("invalid_json"));
    let tokyo = Zone::named(Some(ZONE));
    assert!(html.contains(&tokyo.date_time(older)));
    assert!(!html.contains(&Zone::utc().date_time(older)));
    assert!(!html.contains(EMPTY));
}
