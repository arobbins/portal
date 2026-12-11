use std::borrow::Cow;

use axum::Router;
use axum::extract::Request;
use axum::http::HeaderName;
use axum::middleware::map_request;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::TraceLayer;

use crate::auth::token_purpose::TokenPurpose;
use crate::routes::UNSUBSCRIBE_PATH;
use crate::web::{REQUEST_ID_HEADER, parse_request_id};

const REQUEST_ID: HeaderName = HeaderName::from_static(REQUEST_ID_HEADER);
const HIDDEN: &str = "[link]";

pub fn with_request_log(router: Router) -> Router {
    router
        .layer(TraceLayer::new_for_http().make_span_with(request_span))
        .layer(PropagateRequestIdLayer::new(REQUEST_ID))
        .layer(SetRequestIdLayer::new(REQUEST_ID, MakeRequestUuid))
        .layer(map_request(drop_a_request_id_that_is_not_a_uuid))
}

async fn drop_a_request_id_that_is_not_a_uuid(mut request: Request) -> Request {
    let is_uuid = request
        .headers()
        .get(REQUEST_ID)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_request_id)
        .is_some();
    if !is_uuid {
        request.headers_mut().remove(REQUEST_ID);
    }
    request
}

fn request_span(request: &Request) -> tracing::Span {
    let request_id = request
        .headers()
        .get(REQUEST_ID)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("-");
    tracing::info_span!(
        "request",
        id = %request_id,
        method = %request.method(),
        path = %logged_path(request.uri().path()),
    )
}

fn logged_path(path: &str) -> Cow<'_, str> {
    if path
        .strip_prefix(UNSUBSCRIBE_PATH)
        .is_some_and(|rest| rest.starts_with('/'))
    {
        return Cow::Owned(format!("{UNSUBSCRIBE_PATH}/{HIDDEN}"));
    }
    TokenPurpose::ALL
        .into_iter()
        .find(|purpose| path.starts_with(&purpose.path("")))
        .map_or(Cow::Borrowed(path), |purpose| {
            Cow::Owned(purpose.path(HIDDEN))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_emailed_link_is_logged_without_its_token() {
        for purpose in TokenPurpose::ALL {
            let path = purpose.path("secret-token");
            let logged = logged_path(&path);

            assert!(!logged.contains("secret-token"), "{}", purpose.as_str());
            assert_eq!(logged, purpose.path(HIDDEN));
        }
    }

    #[test]
    fn an_unsubscribe_link_is_logged_without_its_signature() {
        let logged = logged_path("/unsubscribe/usr_x.sign-in-alerts.signature");

        assert_eq!(logged, "/unsubscribe/[link]");
    }

    #[test]
    fn other_paths_are_logged_as_they_are() {
        assert_eq!(logged_path("/account/security"), "/account/security");
        assert_eq!(logged_path("/"), "/");
    }
}
