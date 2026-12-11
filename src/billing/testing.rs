use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::Json;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::billing::queries::{
    query_insert_subscription, query_lock_subscription, query_update_subscription,
};
use crate::billing::subscription::SubscriptionState;
pub use crate::billing::subscription::SubscriptionStatus;
use crate::config::Config;
use crate::env::App;
use crate::ids::UserId;

pub const SECRET_KEY: &str = "sk_test_rust_tests";
pub const WEBHOOK_SECRET: &str = "whsec_rust_tests";

#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub idempotency_key: Option<String>,
    pub stripe_version: Option<String>,
    pub query: Option<String>,
    pub form: Vec<(String, String)>,
}

impl Seen {
    pub fn field(&self, name: &str) -> Option<&str> {
        self.form
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Default)]
struct Fake {
    seen: Mutex<Vec<Seen>>,
    sessions: AtomicUsize,
    customers: AtomicUsize,
    failing_deletes: AtomicUsize,
    cancelled: Mutex<Vec<String>>,
    subscriptions: Mutex<HashMap<String, Value>>,
    invoices: Mutex<Option<Value>>,
    refund_rejection: Mutex<Option<String>>,
    prices: Mutex<Option<Value>>,
    other_prices: Mutex<Vec<Value>>,
    failing_price_lookups: AtomicUsize,
}

pub struct FakeStripe {
    base: String,
    fake: Arc<Fake>,
}

pub fn config_for(base: &str) -> Config {
    Config::from_lookup(|key| match key {
        "APP_BASE_URL" => Some("http://localhost".to_string()),
        "MAIL_TRANSPORT" => Some("log".to_string()),
        "APP_SECRET" => Some(crate::config::TEST_APP_SECRET.to_string()),
        "STRIPE_SECRET_KEY" => Some(SECRET_KEY.to_string()),
        "STRIPE_WEBHOOK_SECRET" => Some(WEBHOOK_SECRET.to_string()),
        "STRIPE_API_BASE" => Some(base.to_string()),
        _ => None,
    })
    .expect("the test configuration is valid")
}

pub fn app_with_stripe_at(base: &str, db: &PgPool) -> App {
    App {
        config: Arc::new(config_for(base)),
        ..App::for_tests(db.clone())
    }
}

pub fn unreachable_stripe(db: &PgPool) -> App {
    app_with_stripe_at("http://127.0.0.1:9", db)
}

impl FakeStripe {
    pub async fn start() -> Self {
        let fake = Arc::new(Fake::default());
        let router = Router::new().fallback(respond).with_state(fake.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await });
        Self { base, fake }
    }

    pub fn app(&self, db: &PgPool) -> App {
        app_with_stripe_at(&self.base, db)
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.fake.seen.lock().unwrap().clone()
    }

    pub fn seen_at(&self, method: &str, path: &str) -> Vec<Seen> {
        self.seen()
            .into_iter()
            .filter(|seen| seen.method == method && seen.path == path)
            .collect()
    }

    pub fn set_subscription(&self, id: &str, object: Value) {
        self.fake
            .subscriptions
            .lock()
            .unwrap()
            .insert(id.to_string(), object);
    }

    pub fn set_invoices(&self, data: Value) {
        *self.fake.invoices.lock().unwrap() = Some(data);
    }

    pub fn set_prices(&self, data: Value) {
        *self.fake.prices.lock().unwrap() = Some(data);
    }

    pub fn add_price(&self, price: Value) {
        self.fake.other_prices.lock().unwrap().push(price);
    }

    pub fn fail_next_price_lookups(&self, count: usize) {
        self.fake
            .failing_price_lookups
            .store(count, Ordering::SeqCst);
    }

    pub fn reject_refunds_with(&self, code: &str) {
        *self.fake.refund_rejection.lock().unwrap() = Some(code.to_string());
    }

    pub fn accept_refunds(&self) {
        *self.fake.refund_rejection.lock().unwrap() = None;
    }

    pub fn stripe(&self) -> crate::stripe::Stripe {
        config_for(&self.base)
            .stripe
            .expect("the test configuration has Stripe")
    }

    pub fn fail_next_deletes(&self, count: usize) {
        self.fake.failing_deletes.store(count, Ordering::SeqCst);
    }
}

pub fn price(id: &str, amount: i64, name: &str, key: &str) -> Value {
    price_every(id, amount, name, key, "month")
}

pub fn price_every(id: &str, amount: i64, name: &str, key: &str, interval: &str) -> Value {
    json!({
        "id": id, "object": "price", "active": true, "type": "recurring", "currency": "usd",
        "unit_amount": amount, "recurring": { "interval": interval, "interval_count": 1 },
        "product": { "id": format!("prod_{key}"), "active": true, "name": name, "metadata": { "plan_key": key } },
    })
}

async fn respond(
    State(fake): State<Arc<Fake>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: String,
) -> (StatusCode, Json<Value>) {
    let path = uri.path().to_string();
    fake.seen.lock().unwrap().push(Seen {
        method: method.to_string(),
        path: path.clone(),
        idempotency_key: headers
            .get("idempotency-key")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string),
        stripe_version: headers
            .get("stripe-version")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string),
        query: uri.query().map(str::to_string),
        form: url::form_urlencoded::parse(body.as_bytes())
            .into_owned()
            .collect(),
    });
    match (method.as_str(), path.as_str()) {
        ("GET", "/v1/prices") => (
            StatusCode::OK,
            Json(page_of(&offered_prices(&fake), uri.query())),
        ),
        ("POST", "/v1/customers") => {
            let n = fake.customers.fetch_add(1, Ordering::SeqCst) + 1;
            (
                StatusCode::OK,
                Json(json!({ "id": format!("cus_fake{n}") })),
            )
        }
        ("POST", "/v1/checkout/sessions") => {
            let n = fake.sessions.fetch_add(1, Ordering::SeqCst) + 1;
            let url = format!("https://checkout.test/cs_{n}");
            (
                StatusCode::OK,
                Json(json!({ "id": format!("cs_{n}"), "url": url })),
            )
        }
        ("GET", "/v1/invoices") => {
            let data = fake.invoices.lock().unwrap().clone().unwrap_or_else(
                || json!([{ "id": "in_fake", "amount_paid": 1200, "payments": { "object": "list", "data": [
                    { "id": "inpay_fake", "status": "paid", "payment": { "type": "payment_intent", "payment_intent": "pi_fake" } },
                ] } }]),
            );
            (
                StatusCode::OK,
                Json(json!({ "object": "list", "data": data })),
            )
        }
        ("POST", "/v1/refunds") => match fake.refund_rejection.lock().unwrap().clone() {
            Some(code) => (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": { "code": code, "message": "Refused" } })),
            ),
            None => (StatusCode::OK, Json(json!({ "id": "re_fake" }))),
        },
        ("GET", _) if path.starts_with("/v1/prices/") => {
            one_price(&fake, path.trim_start_matches("/v1/prices/"))
        }
        ("GET", _) if path.starts_with("/v1/subscriptions/") => {
            let id = path.trim_start_matches("/v1/subscriptions/");
            match fake.subscriptions.lock().unwrap().get(id) {
                Some(object) => (StatusCode::OK, Json(object.clone())),
                None => (StatusCode::NOT_FOUND, Json(json!({ "error": {} }))),
            }
        }
        ("POST", _) if path.starts_with("/v1/customers/") => (
            StatusCode::OK,
            Json(json!({ "id": path.trim_start_matches("/v1/customers/") })),
        ),
        ("POST", "/v1/billing_portal/sessions") => (
            StatusCode::OK,
            Json(json!({ "url": "https://portal.test/bps_1" })),
        ),
        ("DELETE", _) if path.starts_with("/v1/subscriptions/") => {
            let failing = fake.failing_deletes.load(Ordering::SeqCst);
            if failing > 0 {
                fake.failing_deletes.store(failing - 1, Ordering::SeqCst);
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(json!({ "error": {} })),
                );
            }
            let id = path.trim_start_matches("/v1/subscriptions/").to_string();
            let mut cancelled = fake.cancelled.lock().unwrap();
            if cancelled.contains(&id) {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": {
                        "type": "invalid_request_error",
                        "message": format!("A canceled subscription can only update its cancellation_details and metadata. ({id})"),
                    } })),
                );
            }
            cancelled.push(id);
            (StatusCode::OK, Json(json!({ "status": "canceled" })))
        }
        _ => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": { "message": "No such resource" } })),
        ),
    }
}

fn offered_prices(fake: &Fake) -> Value {
    fake.prices.lock().unwrap().clone().unwrap_or_else(|| {
        json!([
            price("price_business", 4900, "Business", "business"),
            price("price_pro", 1200, "Pro", "pro"),
        ])
    })
}

fn one_price(fake: &Fake, id: &str) -> (StatusCode, Json<Value>) {
    let failing = fake.failing_price_lookups.load(Ordering::SeqCst);
    if failing > 0 {
        fake.failing_price_lookups
            .store(failing - 1, Ordering::SeqCst);
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": {} })),
        );
    }
    let offered = offered_prices(fake);
    let others = fake.other_prices.lock().unwrap().clone();
    let known = offered
        .as_array()
        .into_iter()
        .flatten()
        .chain(others.iter());
    match known
        .into_iter()
        .find(|price| price["id"].as_str() == Some(id))
    {
        Some(price) => (StatusCode::OK, Json(price.clone())),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": { "code": "resource_missing", "message": "No such price" } })),
        ),
    }
}

fn page_of(data: &Value, query: Option<&str>) -> Value {
    let params: HashMap<String, String> =
        url::form_urlencoded::parse(query.unwrap_or("").as_bytes())
            .into_owned()
            .collect();
    let all = data.as_array().cloned().unwrap_or_default();
    let limit = params
        .get("limit")
        .and_then(|limit| limit.parse().ok())
        .unwrap_or(10);
    let start = params
        .get("starting_after")
        .and_then(|after| {
            all.iter()
                .position(|item| item["id"].as_str() == Some(after))
        })
        .map_or(0, |at| at + 1);
    let page: Vec<Value> = all.iter().skip(start).take(limit).cloned().collect();
    let has_more = start + page.len() < all.len();
    json!({ "object": "list", "data": page, "has_more": has_more })
}

pub async fn subscribe(
    user_id: UserId,
    plan_key: &str,
    status: SubscriptionStatus,
    db: &PgPool,
) -> String {
    let now = time::OffsetDateTime::now_utc();
    let id = format!("sub_{}", uuid::Uuid::new_v4().simple());
    let renewal = now + time::Duration::days(30);
    let state = SubscriptionState {
        stripe_subscription_id: id.clone(),
        customer_id: "cus_test".to_string(),
        plan_key: plan_key.to_string(),
        plan_name: plan_key.to_string(),
        price_id: format!("price_{plan_key}"),
        status,
        current_period_end: renewal,
        ends_at: (status == SubscriptionStatus::Cancelling).then_some(renewal),
    };
    query_insert_subscription(user_id, &state, now, None, db)
        .await
        .unwrap();
    id
}

pub async fn set_subscription_status(
    stripe_subscription_id: &str,
    status: SubscriptionStatus,
    db: &PgPool,
) {
    let row = query_lock_subscription(stripe_subscription_id, db)
        .await
        .unwrap()
        .unwrap();
    let cancelling = status == SubscriptionStatus::Cancelling;
    let state = SubscriptionState {
        stripe_subscription_id: row.stripe_subscription_id,
        customer_id: "cus_test".to_string(),
        plan_key: row.plan_key,
        plan_name: row.plan_name,
        price_id: row.price_id,
        status,
        current_period_end: row.current_period_end,
        ends_at: cancelling.then_some(row.current_period_end),
    };
    let now = time::OffsetDateTime::now_utc();
    query_update_subscription(row.id, &state, now, None, db)
        .await
        .unwrap();
}
