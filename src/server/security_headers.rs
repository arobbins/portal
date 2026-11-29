use axum::Router;
use axum::http::header::{
    CONTENT_SECURITY_POLICY, HeaderName, HeaderValue, REFERRER_POLICY, STRICT_TRANSPORT_SECURITY,
    X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::config::Config;

#[expect(
    clippy::expect_used,
    reason = "Config validated the address at startup"
)]
pub fn with_security_headers(router: Router, config: &Config) -> Router {
    let policy = content_security_policy(config.dev_tools_origin.as_deref());
    let policy = HeaderValue::from_str(&policy).expect("Config validated TOPCOAT_DEV_URL");
    let router = router
        .layer(fixed(X_FRAME_OPTIONS, "DENY"))
        .layer(header(CONTENT_SECURITY_POLICY, policy))
        .layer(fixed(X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(fixed(REFERRER_POLICY, "strict-origin-when-cross-origin"));
    if !config.secure_cookies() {
        return router;
    }
    router.layer(fixed(
        STRICT_TRANSPORT_SECURITY,
        "max-age=31536000; includeSubDomains",
    ))
}

fn content_security_policy(dev_tools_origin: Option<&str>) -> String {
    let dev_scripts = dev_tools_origin
        .map(|origin| format!(" {origin}"))
        .unwrap_or_default();
    let dev_updates = dev_tools_origin
        .map(|origin| format!(" {origin} {}", origin.replacen("http", "ws", 1)))
        .unwrap_or_default();
    format!(
        "default-src 'self'; script-src 'self' 'unsafe-eval'{dev_scripts}; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self' data:; connect-src 'self'{dev_updates}; object-src 'none'; base-uri 'none'; frame-ancestors 'none'"
    )
}

fn fixed(name: HeaderName, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    header(name, HeaderValue::from_static(value))
}

fn header(name: HeaderName, value: HeaderValue) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(name, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_sites_own_scripts_styles_and_connections_are_allowed() {
        let policy = content_security_policy(None);

        assert!(policy.contains("default-src 'self';"));
        assert!(policy.contains("script-src 'self' 'unsafe-eval';"));
        assert!(policy.contains("style-src 'self'; style-src-attr 'unsafe-inline';"));
        assert!(policy.contains("frame-ancestors 'none'"));
        assert_eq!(policy.matches("unsafe-inline").count(), 1);
        assert!(!policy.contains("http"));
    }

    #[test]
    fn topcoat_dev_may_load_its_script_and_send_live_updates() {
        let policy = content_security_policy(Some("http://127.0.0.1:4000"));

        assert!(policy.contains("script-src 'self' 'unsafe-eval' http://127.0.0.1:4000;"));
        assert!(policy.contains("connect-src 'self' http://127.0.0.1:4000 ws://127.0.0.1:4000;"));
        assert_eq!(policy.matches("unsafe-inline").count(), 1);
    }
}
