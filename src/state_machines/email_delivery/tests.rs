use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::put;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;
use sqlx::PgPool;
use topcoat::asset::AssetBundle;

use super::*;
use crate::action::Caller;
use crate::auth::actions::{ChangeEmail, EmailChangeJob, request_email_change};
use crate::auth::token_purpose::TokenPurpose;
use crate::deliverability::actions::email_delivery_of;
use crate::deliverability::model::EmailDelivery;
use crate::env::App;
use crate::jobs::{Handler, Worker};
use crate::postmark::{PostmarkApi, PostmarkWebhook};
use crate::state_machines::testing::{Browser, assets, latest_link, subjects_to};
use crate::state_machines::{CellResult, failures, write_results};
use crate::user::event_history::query_list_recent_account_events;
use crate::user::events::AccountEventKind;
use crate::user::model::User;
use crate::user::queries::query_get_user_by_id;
use crate::user::testing::{TEST_PASSWORD, active_user};

mod walk;

const HOOK_USER: &str = "hook";
const HOOK_PASSWORD: &str = "hook-password";
const ALERT: &str = "New sign-in to your account";
const REACTIVATE_PATH: &str = "/account/email-delivery/reactivate";

struct Recipient {
    app: App,
    assets: AssetBundle,
    browser: Browser,
    user: Arc<User>,
    cell: u16,
    strangers: u8,
    activated: Activated,
    reports: i64,
    last_hard_bounce: Option<i64>,
    last_report: Option<(&'static str, i64)>,
}

type Activated = Arc<Mutex<Vec<i64>>>;

async fn activate(State(activated): State<Activated>, Path(id): Path<i64>) -> (StatusCode, String) {
    activated.lock().unwrap().push(id);
    (StatusCode::OK, json!({ "Message": "OK" }).to_string())
}

async fn fake_postmark(activated: Activated) -> String {
    let router = Router::new()
        .route("/bounces/{id}/activate", put(activate))
        .with_state(activated);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    base
}

async fn app_with_postmark(db: PgPool, activated: Activated) -> App {
    let app = App::for_tests(db);
    let mut config = (*app.config).clone();
    config.postmark_webhook = Some(PostmarkWebhook::new(
        HOOK_USER.to_string(),
        HOOK_PASSWORD.to_string(),
    ));
    config.postmark_api = Some(PostmarkApi::new(
        "server-token".to_string(),
        &fake_postmark(activated).await,
    ));
    App {
        config: Arc::new(config),
        ..app
    }
}

#[sqlx::test]
async fn every_email_delivery_state_and_event_behaves_as_declared(db: PgPool) {
    let activated = Activated::default();
    let app = app_with_postmark(db, activated.clone()).await;
    let assets = assets();
    let mut cells = Vec::new();
    for (row, &from) in EMAIL_DELIVERY.states.iter().enumerate() {
        for (column, &event) in EMAIL_DELIVERY.events.iter().enumerate() {
            let cell = (row * 16 + column) as u16;
            let email = format!("delivery-{row}-{column}@example.test");
            let mut recipient = Recipient {
                app: app.clone(),
                assets: assets.clone(),
                browser: Browser::new(&app, &assets, address(cell, 173)),
                user: active_user(&email, &app.db).await,
                cell,
                strangers: 0,
                activated: activated.clone(),
                reports: i64::from(cell) * 1000,
                last_hard_bounce: None,
                last_report: None,
            };
            let (actual, accepted, broken) = recipient.run(from, event).await;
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

    write_results(&EMAIL_DELIVERY, &cells);
    let failed = failures(&cells);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

impl Recipient {
    async fn run(
        &mut self,
        from: DeliveryState,
        event: DeliveryEvent,
    ) -> (DeliveryState, bool, Vec<&'static str>) {
        let email = self.user.email.clone();
        assert!(self.browser.sign_in(&email, TEST_PASSWORD).await);
        self.arrange(from).await;
        assert_eq!(self.look().await, from, "arranging {email}");
        self.step(from, event).await
    }

    async fn step(
        &mut self,
        from: DeliveryState,
        event: DeliveryEvent,
    ) -> (DeliveryState, bool, Vec<&'static str>) {
        let events_before = self.delivery_events().await;

        let accepted = self.apply(event).await;
        let seen = self.look().await;
        let mut broken = Vec::new();
        let logged = self.delivery_events().await - events_before;
        if logged != usize::from(seen != from) {
            broken.push(ONE_EVENT_PER_CHANGE);
        }
        if self.alerted_on_new_sign_in().await != (seen == S::Ok) {
            broken.push(ALERTS_ONLY_WHEN_OK);
        }
        if seen == S::Bouncing && self.reactivated_bounce().await != self.last_hard_bounce {
            broken.push(LATEST_BOUNCE_KEPT);
        }
        (seen, accepted, broken)
    }

    async fn arrange(&mut self, from: DeliveryState) {
        match from {
            S::Ok => {
                assert!(self.report("HardBounce").await);
                assert!(self.try_again().await);
            }
            S::Bouncing => assert!(self.report("HardBounce").await),
            S::ReportedAsSpam => assert!(self.report("SpamComplaint").await),
        }
    }

    async fn apply(&mut self, event: DeliveryEvent) -> bool {
        match event {
            E::HardBounce => self.report("HardBounce").await,
            E::SpamComplaint => self.report("SpamComplaint").await,
            E::SoftBounce => self.report("SoftBounce").await,
            E::Replayed => {
                let (kind, id) = self.last_report.unwrap();
                let body = report_body(&self.user.email, kind, id);
                self.deliver(&basic(HOOK_PASSWORD), body).await
            }
            E::Forged => {
                let id = self.next_id();
                let body = report_body(&self.user.email, "HardBounce", id);
                self.deliver(&basic("wrong-password"), body).await
            }
            E::OtherAddressBounces => {
                let other = format!("someone-else-{}@example.test", self.cell);
                let body = report_body(&other, "HardBounce", self.next_id());
                self.deliver(&basic(HOOK_PASSWORD), body).await
            }
            E::TriesAgain => self.try_again().await,
            E::ConfirmsNewAddress => self.confirm_new_address().await,
        }
    }

    fn next_id(&mut self) -> i64 {
        self.reports += 1;
        self.reports
    }

    async fn report(&mut self, kind: &'static str) -> bool {
        let id = self.next_id();
        if kind == "HardBounce" {
            self.last_hard_bounce = Some(id);
        }
        self.last_report = Some((kind, id));
        let body = report_body(&self.user.email, kind, id);
        self.deliver(&basic(HOOK_PASSWORD), body).await
    }

    async fn deliver(&mut self, authorization: &str, body: String) -> bool {
        let header = ("authorization", authorization);
        let response = self
            .browser
            .post_with_header("/webhooks/postmark", header, body)
            .await;
        response.status() == StatusCode::OK
    }

    async fn try_again(&mut self) -> bool {
        let response = self.browser.post(REACTIVATE_PATH, "from=/account").await;
        response.status() == StatusCode::SEE_OTHER
    }

    async fn confirm_new_address(&mut self) -> bool {
        let id = self.next_id();
        let address = format!("moved-{}-{id}@example.test", self.cell);
        let input = ChangeEmail {
            new_email: address.clone(),
            current_password: TEST_PASSWORD.to_string(),
        };
        let caller = Caller::browser(self.user.clone());
        let ip = self.fresh_ip();
        let env = self.app.env(Some(ip.into()));
        let requested = request_email_change(&env, &caller, &input, None).await;
        assert!(requested.unwrap().is_ok());
        let worker = Worker::new(self.app.clone(), vec![Handler::of::<EmailChangeJob>()]);
        while worker.run_next().await.unwrap() {}
        let Some(raw) = latest_link(TokenPurpose::EmailChange, &address, &self.app.db).await else {
            return false;
        };
        let path = TokenPurpose::EmailChange.path(&raw);
        let confirmed = self.browser.post(&path, "").await.status() == StatusCode::SEE_OTHER;
        self.user = query_get_user_by_id(self.user.id, &self.app.db)
            .await
            .unwrap()
            .unwrap()
            .into();
        confirmed
    }

    async fn look(&self) -> DeliveryState {
        let delivery = email_delivery_of(&self.app.env(None), self.user.id)
            .await
            .unwrap();
        match delivery {
            EmailDelivery::Ok => S::Ok,
            EmailDelivery::Bouncing { .. } => S::Bouncing,
            EmailDelivery::ReportedAsSpam { .. } => S::ReportedAsSpam,
        }
    }

    async fn reactivated_bounce(&mut self) -> Option<i64> {
        assert!(self.try_again().await);
        self.activated.lock().unwrap().last().copied()
    }

    async fn delivery_events(&self) -> usize {
        query_list_recent_account_events(self.user.id, 100, &self.app.db)
            .await
            .unwrap()
            .iter()
            .filter(|event| matches!(event.kind, AccountEventKind::Delivery(_)))
            .count()
    }

    async fn alerted_on_new_sign_in(&mut self) -> bool {
        let ip = self.fresh_ip();
        let email = &self.user.email;
        let before = alerts_to(email, &self.app.db).await;
        let mut stranger = Browser::new(&self.app, &self.assets, ip);
        assert!(stranger.sign_in(email, TEST_PASSWORD).await);
        alerts_to(email, &self.app.db).await > before
    }

    fn fresh_ip(&mut self) -> [u8; 4] {
        self.strangers += 1;
        let [high, low] = self.cell.to_be_bytes();
        [10, high, low, self.strangers]
    }
}

async fn alerts_to(email: &str, db: &PgPool) -> usize {
    subjects_to(email, db)
        .await
        .iter()
        .filter(|subject| *subject == ALERT)
        .count()
}

fn address(cell: u16, third: u8) -> [u8; 4] {
    let [high, low] = cell.to_be_bytes();
    [198, 51 + high, third, low]
}

fn basic(password: &str) -> String {
    format!(
        "Basic {}",
        STANDARD.encode(format!("{HOOK_USER}:{password}"))
    )
}

fn report_body(email: &str, kind: &str, id: i64) -> String {
    let record = if kind == "SpamComplaint" {
        "SpamComplaint"
    } else {
        "Bounce"
    };
    json!({ "RecordType": record, "Type": kind, "ID": id, "Email": email }).to_string()
}
