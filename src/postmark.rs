use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use reqwest::header::ACCEPT;
use sha2::Sha256;

pub const DEFAULT_API_BASE: &str = "https://api.postmarkapp.com";
const POSTMARK_TIMEOUT: Duration = Duration::from_secs(10);
const COMPARISON_KEY: &[u8] = b"postmark-webhook-credentials";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationError {
    Refused,
    Unreachable,
}

#[derive(Clone)]
pub struct PostmarkApi {
    client: reqwest::Client,
    server_token: String,
    api_base: String,
}

impl std::fmt::Debug for PostmarkApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PostmarkApi")
            .field("api_base", &self.api_base)
            .finish_non_exhaustive()
    }
}

impl PostmarkApi {
    #[expect(clippy::expect_used, reason = "the TLS backend is compiled in")]
    pub fn new(server_token: String, api_base: &str) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(POSTMARK_TIMEOUT)
                .build()
                .expect("the HTTP client's TLS backend initializes"),
            server_token,
            api_base: api_base.trim_end_matches('/').to_string(),
        }
    }

    pub async fn activate_bounce(&self, bounce_id: i64) -> Result<(), ActivationError> {
        let response = self
            .client
            .put(format!("{}/bounces/{bounce_id}/activate", self.api_base))
            .header("X-Postmark-Server-Token", &self.server_token)
            .header(ACCEPT, "application/json")
            .send()
            .await
            .map_err(|error| {
                tracing::warn!("Postmark can't be reached: {}", error.without_url());
                ActivationError::Unreachable
            })?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        tracing::warn!(bounce_id, %status, "Postmark refused to reactivate a bounce");
        if status.is_server_error() || status.as_u16() == 429 {
            return Err(ActivationError::Unreachable);
        }
        Err(ActivationError::Refused)
    }
}

#[derive(Clone)]
pub struct PostmarkWebhook {
    user: String,
    password: String,
}

impl std::fmt::Debug for PostmarkWebhook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PostmarkWebhook").finish_non_exhaustive()
    }
}

impl PostmarkWebhook {
    pub fn new(user: String, password: String) -> Self {
        Self { user, password }
    }

    pub fn accepts(&self, authorization: Option<&str>) -> bool {
        let given = authorization
            .and_then(|value| value.strip_prefix("Basic "))
            .and_then(|encoded| STANDARD.decode(encoded.trim()).ok())
            .unwrap_or_default();
        let expected = format!("{}:{}", self.user, self.password);
        same_bytes(&given, expected.as_bytes())
    }
}

#[expect(clippy::expect_used, reason = "HMAC takes a key of any length")]
fn tag(bytes: &[u8]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(COMPARISON_KEY).expect("any key length works");
    mac.update(bytes);
    mac
}

fn same_bytes(given: &[u8], expected: &[u8]) -> bool {
    let expected_tag = tag(expected).finalize().into_bytes();
    tag(given).verify_slice(&expected_tag).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn basic(credentials: &str) -> String {
        format!("Basic {}", STANDARD.encode(credentials))
    }

    #[test]
    fn only_the_configured_credentials_are_accepted() {
        let webhook = PostmarkWebhook::new("hook".to_string(), "s3cret".to_string());

        assert!(webhook.accepts(Some(&basic("hook:s3cret"))));
        for wrong in [
            Some(basic("hook:wrong")),
            Some(basic("other:s3cret")),
            Some(basic("hook:s3cret:")),
            Some("Bearer hook:s3cret".to_string()),
            Some("Basic not-base64!".to_string()),
            None,
        ] {
            assert!(!webhook.accepts(wrong.as_deref()), "{wrong:?}");
        }
    }

    #[test]
    fn debug_output_never_shows_secrets() {
        let webhook = PostmarkWebhook::new("hook".to_string(), "s3cret".to_string());
        let api = PostmarkApi::new("server-token-123".to_string(), DEFAULT_API_BASE);

        assert!(!format!("{webhook:?}").contains("s3cret"));
        assert!(!format!("{api:?}").contains("server-token-123"));
    }

    #[tokio::test]
    async fn an_unreachable_postmark_is_reported_as_unreachable() {
        let api = PostmarkApi::new("token".to_string(), "http://127.0.0.1:9");

        assert_eq!(
            api.activate_bounce(1).await,
            Err(ActivationError::Unreachable)
        );
    }
}
