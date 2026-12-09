use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use tower_sessions::{MemoryStore, SessionManagerLayer};

use crate::billing::actions::{PlansProblem, UNAVAILABLE, list_plans};
use crate::billing::testing::{FakeStripe, price, price_every};
use crate::rate_limit::PLAN_LISTS_PER_IP_PER_MINUTE;
use crate::server::router::router;

async fn pricing_html(db: PgPool, stripe: &FakeStripe, path: &str) -> String {
    let assets = crate::assets::bundle_for_tests();
    let app =
        router(stripe.app(&db), assets).layer(SessionManagerLayer::new(MemoryStore::default()));
    let request = Request::get(path)
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

async fn with_yearly_pro() -> FakeStripe {
    let stripe = FakeStripe::start().await;
    stripe.set_prices(json!([
        price("price_pro_monthly", 1200, "Pro", "pro"),
        price("price_business_monthly", 4900, "Business", "business"),
        price_every("price_pro_yearly", 10000, "Pro", "pro", "year"),
        price_every("price_max_yearly", 50000, "Max", "max", "year"),
        price_every("price_lite_yearly", 9999, "Lite", "lite", "year"),
    ]));
    stripe
}

fn shows(html: &str, price: &str) -> bool {
    html.contains(&format!("-->{price}<!--"))
}

fn switch_is_on(html: &str) -> bool {
    let input = html
        .split("<input")
        .find(|input| input.contains("role=\"switch\""))
        .expect("a switch");
    let mut quoted = false;
    let end = input
        .char_indices()
        .find(|(_, character)| {
            quoted ^= *character == '"';
            *character == '>' && !quoted
        })
        .map(|(index, _)| index)
        .expect("a closed tag");
    let tag = &input[..end];
    let checked = tag.matches(" checked=\"\"").count();
    assert!(checked <= 1, "one checked attribute: {tag}");
    checked == 1
}

#[sqlx::test]
async fn without_a_plan_on_both_periods_pricing_has_no_switch(db: PgPool) {
    let stripe = FakeStripe::start().await;
    for path in ["/pricing", "/pricing?billing=monthly"] {
        let html = pricing_html(db.clone(), &stripe, path).await;

        assert!(html.contains("Choose Pro"), "{path}");
        assert!(html.contains("$12 / month"), "{path}");
        assert!(!html.contains("role=\"switch\""), "{path}");
        assert!(!html.contains("Billed yearly"), "{path}");
        assert!(!html.contains("Show monthly prices"), "{path}");
    }
}

#[sqlx::test]
async fn pricing_opens_on_yearly_amounts_for_any_value_but_monthly(db: PgPool) {
    let stripe = with_yearly_pro().await;
    for path in [
        "/pricing",
        "/pricing?billing=yearly",
        "/pricing?billing=weekly",
    ] {
        let html = pricing_html(db.clone(), &stripe, path).await;

        assert_eq!(html.matches("role=\"switch\"").count(), 1, "{path}");
        assert!(switch_is_on(&html), "{path}");
        assert!(shows(&html, "$100 / year"), "{path}");
        assert!(!shows(&html, "$12 / month"), "{path}");
        assert!(!html.contains("$8.33"), "{path}");
        assert!(html.contains("value=\"price_pro_yearly\""), "{path}");
        assert!(!html.contains("value=\"price_pro_monthly\""), "{path}");
        assert!(
            html.contains("href=\"/pricing?billing=monthly\">Show monthly prices"),
            "{path}"
        );
        assert!(!html.contains("Save "), "{path}");
    }
}

#[sqlx::test]
async fn monthly_pricing_shows_monthly_prices_and_links_back_to_yearly(db: PgPool) {
    let stripe = with_yearly_pro().await;
    let html = pricing_html(db, &stripe, "/pricing?billing=monthly").await;

    assert!(!switch_is_on(&html));
    assert!(shows(&html, "$12 / month"));
    assert!(!shows(&html, "$100 / year"));
    assert!(html.contains("value=\"price_pro_monthly\""));
    assert!(!html.contains("value=\"price_pro_yearly\""));
    assert!(html.contains("href=\"/pricing\">Show yearly prices"));
}

#[sqlx::test]
async fn single_period_plans_show_their_one_price_without_a_switch(db: PgPool) {
    let stripe = with_yearly_pro().await;
    for path in ["/pricing", "/pricing?billing=monthly"] {
        let html = pricing_html(db.clone(), &stripe, path).await;

        assert!(html.contains("$49 / month"), "{path}");
        assert!(html.contains(">$500 / year</p>"), "{path}");
        assert!(html.contains(">$99.99 / year</p>"), "{path}");
        assert!(!html.contains("$41.67"), "{path}");
        assert!(html.contains("value=\"price_max_yearly\""), "{path}");
        assert!(html.contains("value=\"price_lite_yearly\""), "{path}");
        assert!(!html.contains(">Billed yearly</p>"), "{path}");
        assert_eq!(html.matches("role=\"switch\"").count(), 1, "{path}");
    }
}

#[sqlx::test]
async fn the_json_ld_keeps_every_price_at_its_real_amount(db: PgPool) {
    let stripe = with_yearly_pro().await;
    let html = pricing_html(db, &stripe, "/pricing").await;

    for amount in [
        "\"12.00\"",
        "\"100.00\"",
        "\"49.00\"",
        "\"500.00\"",
        "\"99.99\"",
    ] {
        assert!(html.contains(amount), "{amount}");
    }
}

#[sqlx::test]
async fn a_signed_out_visitor_can_choose_free_with_a_plain_link_to_register(db: PgPool) {
    let stripe = with_yearly_pro().await;
    let html = pricing_html(db, &stripe, "/pricing").await;

    assert_eq!(html.matches(">Choose Free</a>").count(), 1);
    assert!(html.contains("href=\"/register\""));
    assert!(!html.contains("Current plan"));
}

#[sqlx::test]
async fn pricing_still_lists_the_plans_after_the_api_limit_runs_out(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let visitor = app.env(None);
    for _ in 0..PLAN_LISTS_PER_IP_PER_MINUTE {
        list_plans(&visitor).await.unwrap().unwrap();
    }
    assert_eq!(
        list_plans(&visitor).await.unwrap(),
        Err(PlansProblem::TooManyRequests)
    );

    let html = pricing_html(db, &stripe, "/pricing").await;

    assert!(html.contains("Choose Pro"));
    assert!(!html.contains(UNAVAILABLE));
}
