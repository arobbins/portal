use std::net::SocketAddr;
use std::sync::Arc;

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{
        HeaderValue, Method, StatusCode,
        header::{CACHE_CONTROL, HOST, SET_COOKIE},
    },
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
};
use topcoat::router::RemoteAddr;
use tower_sessions::Session;

use super::context::GlobalState;
use super::features::LazyFeatures;
use crate::auth::session::load_signed_in_user;
use crate::billing::account_features;
use crate::env::App;
use crate::theme::Theme;
use crate::user::model::User;

#[derive(Debug, Clone)]
pub struct CanonicalHost {
    authority: String,
    base_url: String,
}

impl CanonicalHost {
    pub fn from_base_url(base_url: &str) -> Option<Self> {
        let url = url::Url::parse(base_url).ok()?;
        let host = url.host_str()?;
        let authority = match url.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_string(),
        };

        Some(Self {
            authority,
            base_url: base_url.trim_end_matches('/').to_string(),
        })
    }
}

pub async fn redirect_to_canonical_host(
    State(canonical): State<CanonicalHost>,
    req: Request,
    next: Next,
) -> Response {
    let is_page_request = matches!(*req.method(), Method::GET | Method::HEAD);
    let host = req.headers().get(HOST).and_then(|host| host.to_str().ok());

    if is_page_request
        && let Some(host) = host
        && !host.eq_ignore_ascii_case(&canonical.authority)
    {
        let path = req.uri().path_and_query().map_or("/", |path| path.as_str());
        return Redirect::permanent(&format!("{}{path}", canonical.base_url)).into_response();
    }

    next.run(req).await
}

pub async fn run_to_completion(req: Request, next: Next) -> Response {
    tokio::spawn(next.run(req))
        .await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

pub async fn attach_remote_addr(mut req: Request, next: Next) -> Response {
    if let Some(ConnectInfo(addr)) = req.extensions().get::<ConnectInfo<SocketAddr>>().copied() {
        req.extensions_mut().insert(RemoteAddr(addr));
    }

    next.run(req).await
}

fn append_cookies(response: &mut Response, cookies: &std::sync::Mutex<Vec<String>>) {
    let cookies = cookies
        .lock()
        .map(|cookies| cookies.clone())
        .unwrap_or_default();
    for cookie in cookies {
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            response.headers_mut().append(SET_COOKIE, value);
        }
    }
}

fn lazy_features(user: Option<&Arc<User>>, app: &App) -> LazyFeatures {
    let Some(user) = user.cloned() else {
        return LazyFeatures::default();
    };
    let db = app.db.clone();
    LazyFeatures::new(move || {
        let (user, db) = (user.clone(), db.clone());
        async move { Ok(account_features(&user, &db).await?) }
    })
}

fn global_state(
    app: &App,
    current_user: Option<Arc<User>>,
    theme: Theme,
    response_cookies: Arc<std::sync::Mutex<Vec<String>>>,
) -> GlobalState {
    GlobalState {
        year: app.clock.now().year(),
        features: Arc::new(lazy_features(current_user.as_ref(), app)),
        current_user,
        theme,
        response_cookies,
        toast_open: Arc::default(),
    }
}

pub async fn inject_globals(
    State(app): State<App>,
    session: Session,
    mut req: Request,
    next: Next,
) -> Response {
    let current_user = match load_signed_in_user(&session, &app).await {
        Ok(user) => user,
        Err(e) => {
            tracing::error!("Failed to load signed-in user: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let theme = Theme::from_headers(req.headers());
    let is_signed_in = current_user.is_some();

    let response_cookies = Arc::default();
    let state = global_state(&app, current_user, theme, Arc::clone(&response_cookies));
    req.extensions_mut().insert(state);

    let mut response = next.run(req).await;
    append_cookies(&mut response, &response_cookies);
    if is_signed_in {
        response
            .headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canonical_host_keeps_a_port_and_drops_a_trailing_slash() {
        let host = CanonicalHost::from_base_url("http://localhost:3000/").unwrap();
        assert_eq!(host.authority, "localhost:3000");
        assert_eq!(host.base_url, "http://localhost:3000");

        let host = CanonicalHost::from_base_url("https://example.test").unwrap();
        assert_eq!(host.authority, "example.test");
        assert!(CanonicalHost::from_base_url("not a url").is_none());
    }
}
