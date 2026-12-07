use sqlx::PgPool;

use super::*;
use crate::action::Caller;
use crate::env::{App, Clock};
use crate::passkeys::testing::session;
use crate::user::testing::active_user;

#[sqlx::test]
async fn not_now_snoozes_the_prompt_by_the_app_clock(db: PgPool) {
    let at = time::macros::datetime!(2031-03-04 05:06:07 UTC);
    let app_at = |when| App {
        clock: Clock::Fixed(when),
        ..App::for_tests(db.clone())
    };
    let user = active_user("snoozer@example.test", &db).await;
    let caller = Caller::browser(user.clone());
    let snooze = time::Duration::days(PROMPT_SNOOZE_DAYS.into());

    answer_passkey_prompt(
        &app_at(at).env(None),
        &session(),
        &caller,
        PromptAnswer::NotNow,
    )
    .await
    .unwrap()
    .unwrap();

    let due = async |when| {
        passkey_prompt_due(&app_at(when).env(None), user.id)
            .await
            .unwrap()
    };
    assert!(!due(at + snooze - time::Duration::minutes(1)).await);
    assert!(due(at + snooze).await);
}
