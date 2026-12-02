use axum::http::StatusCode;
use sqlx::PgPool;
use time::Duration;
use topcoat::asset::AssetBundle;

use super::*;
use crate::api::scope::ApiScope;
use crate::billing::testing::{SubscriptionStatus, subscribe};
use crate::env::{App, Clock};
use crate::oauth::lifecycle::delete_expired;
use crate::oauth::secrets::REQUEST_IDLE_LIMIT;
use crate::oauth::testing::{REDIRECT_URI, test_client};
use crate::rate_limit::AUTHORIZATION_STARTS_PER_IP_PER_HOUR;
use crate::routes::OAUTH_AUTHORIZE_PATH;
use crate::secret::PublicIdKind;
use crate::state_machines::testing::oauth::{
    TOKEN_PATH, approve_form, code_form, deny_form, param_of, start_path,
};
use crate::state_machines::testing::{Browser, assets, location};
use crate::state_machines::{CellResult, failures, write_results};
use crate::user::testing::{TEST_PASSWORD, active_user};

mod walk;

const SCOPES: &[ApiScope] = &[ApiScope::ProfileRead];
const EIGHT_MINUTES: Duration = Duration::minutes(8);

struct Owner {
    app: App,
    browser: Browser,
    client_id: String,
    request: Option<String>,
    code: Option<String>,
    answer: Option<String>,
    refused_cleanly: Option<bool>,
    exchanged_ok: bool,
}

#[sqlx::test]
async fn every_authorization_request_state_and_event_behaves_as_declared(db: PgPool) {
    let app = App::for_tests(db.clone());
    let assets = assets();
    let mut cells = Vec::new();
    for (row, &from) in AUTHORIZATION_REQUEST.states.iter().enumerate() {
        for (column, &event) in AUTHORIZATION_REQUEST.events.iter().enumerate() {
            let cell = u32::try_from(row * 16 + column).unwrap();
            let mut owner = Owner::arrange(&app, &assets, cell, from).await;
            let (actual, accepted, broken) = owner.step(from, event).await;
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

    write_results(&AUTHORIZATION_REQUEST, &cells);
    let failed = failures(&cells);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

impl Owner {
    async fn step(
        &mut self,
        from: RequestState,
        event: RequestEvent,
    ) -> (RequestState, bool, Vec<&'static str>) {
        let accepted = self.apply(event).await;
        let actual = self.state().await;
        let broken = self.broken_rules(from, event, accepted, actual).await;
        (actual, accepted, broken)
    }

    async fn arrange(app: &App, assets: &AssetBundle, cell: u32, from: RequestState) -> Self {
        let email = format!("owner-{cell}@example.test");
        let user = active_user(&email, &app.db).await;
        subscribe(user.id, "pro", SubscriptionStatus::Active, &app.db).await;
        let mut owner = Self {
            app: app.clone(),
            browser: Browser::new(app, assets, (0x0e00_0000 + cell).to_be_bytes()),
            client_id: test_client(&app.db).await,
            request: None,
            code: None,
            answer: None,
            refused_cleanly: None,
            exchanged_ok: false,
        };
        assert!(owner.browser.sign_in(&email, TEST_PASSWORD).await);
        let steps: &[RequestEvent] = match from {
            S::New => &[],
            S::Pending => &[E::Start],
            S::Approved => &[E::Start, E::Approve],
            S::ApprovedIdle => &[E::Start, E::Approve, E::ReturnsAfterEightMinutes],
            S::Dead => &[E::Start, E::WaitElevenMinutes],
            S::DeadApproved => &[E::Start, E::Approve, E::WaitElevenMinutes],
            S::Gone => &[E::Start, E::Deny],
        };
        for &step in steps {
            assert!(owner.apply(step).await, "arranging {email}: {step:?}");
        }
        assert_eq!(owner.state().await, from, "arranging {email}");
        owner
    }

    async fn apply(&mut self, event: RequestEvent) -> bool {
        match event {
            E::Start => self.start().await,
            E::StartTooOften => self.start_too_often().await,
            E::ReturnsAfterEightMinutes => {
                self.browser.minutes += 8;
                let path = format!("{OAUTH_AUTHORIZE_PATH}?request={}", self.request_id());
                self.browser.get(&path).await;
                true
            }
            E::Approve => {
                let form = approve_form(&self.request_id(), SCOPES, TEST_PASSWORD);
                self.answer(&form).await;
                let code = param_of(self.answer.as_deref(), "code");
                let approved = code.is_some();
                if approved {
                    self.code = code;
                }
                approved
            }
            E::ApproveAnotherRequest => self.approve_another().await,
            E::Deny => {
                self.answer(&deny_form(&self.request_id())).await;
                param_of(self.answer.as_deref(), "error").as_deref() == Some("access_denied")
            }
            E::ExchangeCode => self.exchange_held_code().await,
            E::WaitElevenMinutes => {
                self.browser.minutes += 11;
                true
            }
            E::Cleanup => {
                let later = App {
                    clock: Clock::Fixed(self.browser.now()),
                    ..self.app.clone()
                };
                delete_expired(&later).await.unwrap() > 0
            }
        }
    }

    async fn start(&mut self) -> bool {
        let path = start_path(&self.app, &self.client_id, SCOPES);
        let response = self.browser.get(&path).await;
        let started = param_of(location(&response).as_deref(), "request");
        if self.request.is_none() {
            self.request = started.clone();
        }
        response.status() == StatusCode::SEE_OTHER && started.is_some()
    }

    async fn start_too_often(&mut self) -> bool {
        let path = start_path(&self.app, &self.client_id, SCOPES);
        for _ in 0..AUTHORIZATION_STARTS_PER_IP_PER_HOUR {
            self.browser.get(&path).await;
        }
        let before = self.stored_requests().await;
        let response = self.browser.get(&path).await;
        let status = response.status();
        let unchanged = self.stored_requests().await == before;
        self.refused_cleanly = Some(status == StatusCode::TOO_MANY_REQUESTS && unchanged);
        status == StatusCode::SEE_OTHER
    }

    async fn approve_another(&mut self) -> bool {
        let path = start_path(&self.app, &self.client_id, SCOPES);
        let started = self.browser.get(&path).await;
        let Some(request) = param_of(location(&started).as_deref(), "request") else {
            return false;
        };
        let form = approve_form(&request, SCOPES, TEST_PASSWORD);
        let approved = self.browser.post(OAUTH_AUTHORIZE_PATH, &form).await;
        param_of(location(&approved).as_deref(), "code").is_some()
    }

    async fn stored_requests(&self) -> i64 {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM oauth_requests r JOIN oauth_clients c ON c.id = r.client_id WHERE c.client_id = $1"#,
            self.client_id
        )
        .fetch_one(&self.app.db)
        .await
        .unwrap()
    }

    async fn answer(&mut self, form: &str) {
        let response = self.browser.post(OAUTH_AUTHORIZE_PATH, form).await;
        self.answer = location(&response).filter(|to| to.starts_with(REDIRECT_URI));
    }

    async fn exchange(&mut self) -> bool {
        let code = self
            .code
            .clone()
            .unwrap_or_else(|| "wsc_never_issued".to_string());
        let form = code_form(&self.app, &self.client_id, &code);
        self.browser.post(TOKEN_PATH, &form).await.status() == StatusCode::OK
    }

    async fn exchange_held_code(&mut self) -> bool {
        let held = self.holds_code().await;
        self.exchanged_ok = self.exchange().await;
        held && !self.holds_code().await
    }

    async fn holds_code(&self) -> bool {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM oauth_requests WHERE public_id = $1 AND status = 'approved') AS "held!""#,
            self.request_id()
        )
        .fetch_one(&self.app.db)
        .await
        .unwrap()
    }

    fn request_id(&self) -> String {
        self.request
            .clone()
            .unwrap_or_else(|| PublicIdKind::AuthorizationRequest.generate())
    }

    async fn state(&self) -> RequestState {
        let Some(request) = &self.request else {
            return S::New;
        };
        let row = sqlx::query!(
            "SELECT status, acted_at FROM oauth_requests WHERE public_id = $1",
            request
        )
        .fetch_optional(&self.app.db)
        .await
        .unwrap();
        match row {
            None => S::Gone,
            Some(row) if self.browser.now() - row.acted_at >= REQUEST_IDLE_LIMIT => {
                if row.status == "approved" {
                    S::DeadApproved
                } else {
                    S::Dead
                }
            }
            Some(row)
                if row.status == "approved"
                    && self.browser.now() - row.acted_at >= EIGHT_MINUTES =>
            {
                S::ApprovedIdle
            }
            Some(row) if row.status == "approved" => S::Approved,
            Some(_) => S::Pending,
        }
    }

    async fn broken_rules(
        &mut self,
        from: RequestState,
        event: RequestEvent,
        accepted: bool,
        actual: RequestState,
    ) -> Vec<&'static str> {
        let mut broken = Vec::new();
        if event == E::ReturnsAfterEightMinutes && from == S::Pending && !self.touched_now().await {
            broken.push(KEPT_ALIVE);
        }
        if matches!(event, E::Approve | E::Deny) && accepted && !self.answered_with_state() {
            broken.push(ANSWERS_GO_BACK_TO_THE_APP);
        }
        let approved_again = event == E::ApproveAnotherRequest && from == S::Approved;
        if approved_again && self.exchange().await {
            broken.push(APPROVING_AGAIN_REVOKES_UNUSED_CODES);
        }
        if event == E::StartTooOften && self.refused_cleanly != Some(true) {
            broken.push(OVER_THE_LIMIT_STORES_NOTHING);
        }
        let dead_code_worked =
            from == S::DeadApproved && event == E::ExchangeCode && self.exchanged_ok;
        if dead_code_worked || !self.code_once_and_hashed(event, accepted, actual).await {
            broken.push(CODE_ONCE_AND_HASHED);
        }
        broken
    }

    async fn touched_now(&self) -> bool {
        let acted_at = sqlx::query_scalar!(
            "SELECT acted_at FROM oauth_requests WHERE public_id = $1",
            self.request_id()
        )
        .fetch_optional(&self.app.db)
        .await
        .unwrap();
        acted_at.is_some_and(|at| (self.browser.now() - at).abs() < Duration::seconds(1))
    }

    fn answered_with_state(&self) -> bool {
        param_of(self.answer.as_deref(), "state").as_deref() == Some("state-1")
    }

    async fn code_once_and_hashed(
        &mut self,
        event: RequestEvent,
        accepted: bool,
        actual: RequestState,
    ) -> bool {
        let Some(code) = self.code.clone() else {
            return true;
        };
        let stored_raw = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM oauth_requests WHERE code_hash = $1) AS "found!""#,
            code
        )
        .fetch_one(&self.app.db)
        .await
        .unwrap();
        let used = event == E::ExchangeCode && accepted;
        if used || actual == S::Dead {
            return !stored_raw && !self.exchange().await;
        }
        !stored_raw
    }
}
