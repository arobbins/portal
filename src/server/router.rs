use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, HeaderValue};
use axum::{Router, middleware};
use topcoat::asset::AssetBundle;
use topcoat::router::tower::TowerService;
use tower::Layer;
use tower_http::services::ServeDir;
use tower_http::set_header::{SetResponseHeader, SetResponseHeaderLayer};
use tower_http::timeout::TimeoutLayer;

use crate::env::App;
use crate::health;
use crate::server::request_log::with_request_log;
use crate::server::security_headers::with_security_headers;
use crate::web::{CanonicalHost, attach_remote_addr, inject_globals, redirect_to_canonical_host};

const REQUEST_DEADLINE: Duration = Duration::from_secs(30);
const FONTS_PATH: &str = "/assets/fonts";
const BUNDLED_ASSETS_PATH: &str = "/_topcoat/assets/{*file}";
const FONT_CACHE: &str = "public, max-age=31536000, immutable";

#[expect(
    clippy::expect_used,
    reason = "Config validated the address at startup"
)]
pub fn router(app: App, assets: AssetBundle) -> Router {
    let config = app.config.clone();
    let canonical_host =
        CanonicalHost::from_base_url(app.config.origin()).expect("Config validated APP_BASE_URL");
    let health = health::router(app.db.clone());
    let pages = TowerService::new(crate::app::router(app.clone(), assets));

    let site = Router::new()
        .fallback_service(pages.clone())
        .layer(middleware::from_fn_with_state(app, inject_globals))
        .route_service(BUNDLED_ASSETS_PATH, pages)
        .nest_service(FONTS_PATH, fonts())
        .layer(middleware::from_fn(attach_remote_addr))
        .layer(middleware::from_fn_with_state(
            canonical_host,
            redirect_to_canonical_host,
        ));

    with_request_log(with_security_headers(site, &config).merge(health))
}

fn fonts() -> SetResponseHeader<ServeDir, HeaderValue> {
    SetResponseHeaderLayer::if_not_present(CACHE_CONTROL, HeaderValue::from_static(FONT_CACHE))
        .layer(ServeDir::new("assets/fonts"))
}

pub fn request_deadline() -> TimeoutLayer {
    TimeoutLayer::with_status_code(StatusCode::SERVICE_UNAVAILABLE, REQUEST_DEADLINE)
}
