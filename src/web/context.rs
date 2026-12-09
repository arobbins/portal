use std::sync::Arc;

use topcoat::{
    Error, Result,
    context::{Cx, context, try_context},
    router::request::{self, client_ip},
};
use tower_sessions::Session;

use super::features::LazyFeatures;
use crate::config::Config;
use crate::env::{App, Env};
use crate::theme::Theme;
use crate::user::model::User;

#[derive(Debug, Clone, Default)]
pub struct GlobalState {
    pub year: i32,
    pub current_user: Option<Arc<User>>,
    pub features: Arc<LazyFeatures>,
    pub theme: Theme,
    pub response_cookies: Arc<std::sync::Mutex<Vec<String>>>,
    pub toast_open: Arc<std::sync::atomic::AtomicBool>,
}

pub fn mark_toast_open(cx: &Cx) {
    globals(cx)
        .toast_open
        .store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn toast_is_open(cx: &Cx) -> bool {
    globals(cx)
        .toast_open
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_response_cookie(cx: &Cx, cookie: String) {
    if let Ok(mut cookies) = globals(cx).response_cookies.lock() {
        cookies.push(cookie);
    }
}

pub fn globals(cx: &Cx) -> GlobalState {
    request::extensions(cx)
        .get::<GlobalState>()
        .cloned()
        .unwrap_or_default()
}

pub fn session(cx: &Cx) -> Result<Session> {
    request::extensions(cx)
        .get::<Session>()
        .cloned()
        .ok_or_else(|| Error::msg("session layer is not installed"))
}

pub fn app(cx: &Cx) -> &App {
    context::<App>(cx)
}

pub const REQUEST_ID_HEADER: &str = "x-request-id";

pub fn parse_request_id(value: &str) -> Option<String> {
    uuid::Uuid::parse_str(value).ok().map(|id| id.to_string())
}

pub fn env(cx: &Cx) -> Env<'_> {
    let request_id = request::headers(cx)
        .get(REQUEST_ID_HEADER)
        .and_then(|value| value.to_str().ok());
    app(cx).env(client_ip(cx)).with_request_id(request_id)
}

pub fn config(cx: &Cx) -> &Config {
    &app(cx).config
}

pub fn failure<P: Copy + Send + Sync + 'static>(cx: &Cx) -> Option<P> {
    try_context::<P>(cx).copied()
}

pub fn redisplay<T: Send + Sync + 'static>(path: impl Into<String>, failure: T) -> Error {
    topcoat::router::error::rewrite(path.into(), topcoat::router::Body::empty())
        .method(topcoat::router::Method::GET)
        .with(failure)
        .into()
}
