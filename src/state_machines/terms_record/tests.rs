use axum::http::StatusCode;
use sqlx::PgPool;
use topcoat::asset::AssetBundle;

use super::*;
use crate::auth::actions::finish_registrations;
use crate::auth::token_purpose::TokenPurpose;
use crate::env::App;
use crate::ids::UserId;
use crate::routes::LOGIN_PATH;
use crate::state_machines::testing::{Browser, assets, latest_link, location};
use crate::state_machines::{CellResult, failures, write_results};
use crate::terms::actions::{clear_terms, terms_records_of};
use crate::terms::pages::terms_toast::TOAST_TEXT;
use crate::terms::record::TermsRecordKind;
use crate::terms::version::CURRENT_TERMS;
use crate::user::event_history::query_list_recent_account_events;
use crate::user::events::AccountEventKind;
use crate::user::queries::query_get_user_by_email;
use crate::user::testing::{TEST_PASSWORD, active_user};

mod walk;

const ACCOUNT_PATH: &str = "/account";

struct Reader {
    app: App,
    assets: AssetBundle,
    browser: Browser,
    email: String,
    ip: [u8; 4],
}

#[sqlx::test]
async fn every_terms_record_state_and_event_behaves_as_declared(db: PgPool) {
    let app = App::for_tests(db.clone());
    let assets = assets();
    let mut cells = Vec::new();
    for (row, &from) in TERMS_RECORD.states.iter().enumerate() {
        for (column, &event) in TERMS_RECORD.events.iter().enumerate() {
            let mut reader = Reader {
                app: app.clone(),
                assets: assets.clone(),
                browser: Browser::new(&app, &assets, [198, 51, 171, (row * 16 + column) as u8]),
                email: format!("terms-{row}-{column}@example.test"),
                ip: [198, 51, 172, (row * 16 + column) as u8],
            };
            let (actual, accepted, broken) = reader.run(from, event).await;
            cells.push(CellResult {
                from,
                event,
                expected: expect(from, event),
                actual: Some(actual),
                accepted,
                broken,
            });
        }
    }

    write_results(&TERMS_RECORD, &cells);
    let failed = failures(&cells);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

impl Reader {
    async fn run(
        &mut self,
        from: TermsState,
        event: TermsEvent,
    ) -> (TermsState, bool, Vec<&'static str>) {
        self.arrange(from).await;
        assert_eq!(self.look().await, from, "arranging {}", self.email);
        self.step(from, event).await
    }

    async fn step(
        &mut self,
        from: TermsState,
        event: TermsEvent,
    ) -> (TermsState, bool, Vec<&'static str>) {
        let events_before = self.terms_events().await;

        let accepted = self.apply(event).await;
        let seen = self.look().await;
        let mut broken = Vec::new();
        let recorded = matches!(from, S::New | S::NoRecord) && matches!(seen, S::Shown | S::Agreed);
        if self.terms_events().await - events_before != usize::from(recorded) {
            broken.push(ONE_EVENT_PER_RECORD);
        }
        if from != S::New && self.banner_shown().await != (seen == S::NoRecord) {
            broken.push(BANNER_UNTIL_RECORDED);
        }
        (seen, accepted, broken)
    }

    async fn arrange(&mut self, from: TermsState) {
        match from {
            S::New => {}
            S::NoRecord => {
                active_user(&self.email, &self.app.db).await;
                assert!(self.browser.sign_in(&self.email, TEST_PASSWORD).await);
            }
            S::Shown => {
                active_user(&self.email, &self.app.db).await;
                assert!(self.browser.sign_in(&self.email, TEST_PASSWORD).await);
                self.browser.get("/terms").await;
            }
            S::Agreed => {
                assert!(self.register().await);
                self.confirm_email().await;
            }
        }
    }

    async fn confirm_email(&mut self) {
        let raw = latest_link(TokenPurpose::EmailVerification, &self.email, &self.app.db)
            .await
            .unwrap();
        let form = format!("password={TEST_PASSWORD}&confirm_password={TEST_PASSWORD}");
        let path = TokenPurpose::EmailVerification.path(&raw);
        let response = self.browser.post(&path, &form).await;
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        let landed = location(&response).unwrap();
        assert_ne!(landed, LOGIN_PATH);
        self.browser.get(&landed).await;
    }

    async fn apply(&mut self, event: TermsEvent) -> bool {
        match event {
            E::Registers => self.register().await,
            E::ReadsTerms => self.browser.get("/terms").await.status() == StatusCode::OK,
            E::ReadsPrivacy => self.browser.get("/privacy").await.status() == StatusCode::OK,
            E::Dismisses => {
                let form = format!("return_to={ACCOUNT_PATH}");
                let response = self.browser.post("/account/terms/dismiss", &form).await;
                location(&response).as_deref() == Some(ACCOUNT_PATH)
            }
            E::AdminClears => clear_terms(&self.app.db, &self.email).await.is_ok(),
        }
    }

    async fn register(&mut self) -> bool {
        let mut stranger = Browser::new(&self.app, &self.assets, self.ip);
        let form = format!("name=Reader&email={}", self.email.replace('@', "%40"));
        let response = stranger.post("/register", &form).await;
        finish_registrations(&self.app).await;
        response.status() == StatusCode::SEE_OTHER
    }

    async fn user_id(&self) -> Option<UserId> {
        query_get_user_by_email(&self.email, &self.app.db)
            .await
            .unwrap()
            .map(|user| user.id)
    }

    async fn look(&self) -> TermsState {
        let Some(user_id) = self.user_id().await else {
            return S::New;
        };
        let records = terms_records_of(&self.app.env(None), user_id)
            .await
            .unwrap();
        let current = records
            .iter()
            .find(|record| record.version == CURRENT_TERMS.date());
        match current.map(|record| record.kind) {
            None => S::NoRecord,
            Some(TermsRecordKind::Shown) => S::Shown,
            Some(TermsRecordKind::Agreed) => S::Agreed,
        }
    }

    async fn terms_events(&self) -> usize {
        let Some(user_id) = self.user_id().await else {
            return 0;
        };
        query_list_recent_account_events(user_id, 100, &self.app.db)
            .await
            .unwrap()
            .iter()
            .filter(|event| matches!(event.kind, AccountEventKind::Terms(_)))
            .count()
    }

    async fn banner_shown(&mut self) -> bool {
        let response = self.browser.get(ACCOUNT_PATH).await;
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        String::from_utf8_lossy(&body).contains(TOAST_TEXT)
    }
}
