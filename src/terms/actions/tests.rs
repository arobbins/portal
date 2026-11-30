use sqlx::PgPool;
use time::macros::datetime;

use super::*;
use crate::action::{ActionError, Denied};
use crate::api::scope::ApiScope;
use crate::env::{App, Clock};
use crate::ids::ApiTokenId;
use crate::user::testing::active_user;

async fn terms_events(user_id: UserId, db: &PgPool) -> Vec<(String, serde_json::Value)> {
    sqlx::query!(
        "SELECT kind, detail FROM account_events WHERE user_id = $1 AND kind LIKE 'terms_%' ORDER BY id",
        user_id.get()
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.kind, row.detail))
    .collect()
}

fn fixed_app(db: &PgPool) -> App {
    let mut app = App::for_tests(db.clone());
    app.clock = Clock::Fixed(datetime!(2026-11-29 10:00 UTC));
    app
}

#[sqlx::test]
async fn being_shown_the_terms_is_recorded_once(db: PgPool) {
    let user = active_user("shown@example.test", &db).await;
    let app = fixed_app(&db);
    let env = app.env(None);
    let caller = Caller::browser(user.clone());
    assert!(terms_notice_due(&env, user.id).await.unwrap());

    note_terms_shown(&env, &caller).await.unwrap().unwrap();
    note_terms_shown(&env, &caller).await.unwrap().unwrap();

    assert!(!terms_notice_due(&env, user.id).await.unwrap());
    let records = terms_records_of(&env, user.id).await.unwrap();
    assert_eq!(
        records,
        vec![TermsRecord {
            version: CURRENT_TERMS.date(),
            kind: TermsRecordKind::Shown,
            recorded_at: datetime!(2026-11-29 10:00 UTC),
        }]
    );
    assert_eq!(
        terms_events(user.id, &db).await,
        vec![(
            "terms_shown".to_string(),
            json!({ "version": "2026-11-29" })
        )]
    );
}

#[sqlx::test]
async fn an_agreement_is_never_downgraded_to_shown(db: PgPool) {
    let user = active_user("agreed@example.test", &db).await;
    let app = fixed_app(&db);
    let env = app.env(None);
    let mut tx = db.begin().await.unwrap();
    record_agreement(&env, user.id, &TermsAgreement::current(&env), &mut tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    note_terms_shown(&env, &Caller::browser(user.clone()))
        .await
        .unwrap()
        .unwrap();

    let records = terms_records_of(&env, user.id).await.unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind, TermsRecordKind::Agreed);
    assert_eq!(
        terms_events(user.id, &db).await,
        vec![(
            "terms_agreed".to_string(),
            json!({ "version": "2026-11-29" })
        )]
    );
}

#[sqlx::test]
async fn an_unknown_version_is_never_recorded_as_agreed(db: PgPool) {
    let user = active_user("forged@example.test", &db).await;
    let app = fixed_app(&db);
    let env = app.env(None);
    let forged = TermsAgreement {
        version: "2030-01-01".to_string(),
        agreed_at: 0,
    };
    let mut tx = db.begin().await.unwrap();
    record_agreement(&env, user.id, &forged, &mut tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    assert!(terms_records_of(&env, user.id).await.unwrap().is_empty());
    assert!(terms_events(user.id, &db).await.is_empty());
}

#[sqlx::test]
async fn api_tokens_cannot_record_the_terms(db: PgPool) {
    let user = active_user("token@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let token = Caller::api_token(user.clone(), ApiTokenId::new(1), ApiScope::ALL.to_vec());

    let outcome = note_terms_shown(&env, &token).await.unwrap();

    assert_eq!(outcome, Err(ActionError::Denied(Denied::BrowserOnly)));
    assert!(terms_records_of(&env, user.id).await.unwrap().is_empty());
    assert!(terms_events(user.id, &db).await.is_empty());
}

#[sqlx::test]
async fn clearing_the_terms_reports_what_it_removed(db: PgPool) {
    let user = active_user("cleared@example.test", &db).await;
    let app = fixed_app(&db);
    let env = app.env(None);
    note_terms_shown(&env, &Caller::browser(user.clone()))
        .await
        .unwrap()
        .unwrap();

    let cleared = clear_terms(&db, &user.email).await.unwrap();
    let again = clear_terms(&db, &user.email).await.unwrap();
    let nobody = clear_terms(&db, "nobody@example.test").await.unwrap();

    assert_eq!(
        cleared.report(&user.email),
        "Removed 1 terms record for cleared@example.test: shown 2026-11-29 on 2026-11-29T10:00:00Z"
    );
    assert_eq!(
        again.report(&user.email),
        "No terms records for cleared@example.test"
    );
    assert_eq!(nobody, ClearedTerms::NoAccount);
    assert_eq!(
        nobody.report("nobody@example.test"),
        "No account for nobody@example.test"
    );
    assert!(terms_notice_due(&env, user.id).await.unwrap());
}

#[test]
fn a_cleared_agreement_says_it_was_agreed() {
    let cleared = ClearedTerms::Cleared(vec![TermsRecord {
        version: CURRENT_TERMS.date(),
        kind: TermsRecordKind::Agreed,
        recorded_at: datetime!(2026-11-29 09:30 UTC),
    }]);

    assert_eq!(
        cleared.report("a@example.test"),
        "Removed 1 terms record for a@example.test: agreed to 2026-11-29 on 2026-11-29T09:30:00Z"
    );
}
