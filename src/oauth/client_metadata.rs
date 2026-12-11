use serde::Deserialize;
use topcoat::router::StatusCode;

use crate::action::{ActionProblem, ProblemSpec};
use crate::oauth::redirect::{MAX_REDIRECT_URIS, is_allowed_redirect, return_host};
use crate::user::name::check_name;

pub(super) const PUBLIC_CLIENT: &str = "none";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationProblem {
    InvalidRedirectUri,
    InvalidMetadata,
    TooManyRegistrations,
}

impl ActionProblem for RegistrationProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::InvalidRedirectUri => ProblemSpec::new(
                "invalid_redirect_uri",
                "Send 1 to 10 redirect_uris, each https or http on a loopback host (127.0.0.1, [::1] or localhost), without a fragment.",
            )
            .with_status(StatusCode::BAD_REQUEST),
            Self::InvalidMetadata => ProblemSpec::new(
                "invalid_client_metadata",
                "Only public clients can register: offer token_endpoint_auth_method \"none\" (or list it in token_endpoint_auth_methods_supported), and send a client_name of at most 100 characters.",
            )
            .with_status(StatusCode::BAD_REQUEST),
            Self::TooManyRegistrations => ProblemSpec::new(
                "too_many_requests",
                "Too many clients registered from this address. Try again in an hour.",
            )
            .with_status(StatusCode::TOO_MANY_REQUESTS),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ClientMetadata {
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client_name: Option<String>,
    #[serde(default)]
    pub redirect_uris: Vec<String>,
    #[serde(default)]
    pub token_endpoint_auth_method: Option<String>,
    #[serde(default)]
    pub token_endpoint_auth_methods_supported: Option<Vec<String>>,
}

pub struct CheckedClient {
    pub name: String,
    pub redirect_uris: Vec<String>,
}

pub fn check_metadata(metadata: &ClientMetadata) -> Result<CheckedClient, RegistrationProblem> {
    let uris = &metadata.redirect_uris;
    if uris.is_empty()
        || uris.len() > MAX_REDIRECT_URIS
        || !uris.iter().all(|uri| is_allowed_redirect(uri))
    {
        return Err(RegistrationProblem::InvalidRedirectUri);
    }
    if !offers_public_client(metadata) {
        return Err(RegistrationProblem::InvalidMetadata);
    }
    let fallback = return_host(&uris[0]);
    let name = match metadata.client_name.as_deref() {
        Some(name) if name.chars().any(char::is_control) => {
            return Err(RegistrationProblem::InvalidMetadata);
        }
        Some(name) => check_name(name).map_err(|_| RegistrationProblem::InvalidMetadata)?,
        None => fallback.as_str(),
    };
    Ok(CheckedClient {
        name: name.to_string(),
        redirect_uris: uris.clone(),
    })
}

fn offers_public_client(metadata: &ClientMetadata) -> bool {
    let preferred = metadata.token_endpoint_auth_method.as_deref();
    let supported = metadata.token_endpoint_auth_methods_supported.as_deref();
    match (preferred, supported) {
        (None, None) => true,
        (preferred, supported) => {
            preferred == Some(PUBLIC_CLIENT)
                || supported.is_some_and(|methods| methods.iter().any(|m| m == PUBLIC_CLIENT))
        }
    }
}

#[cfg(test)]
#[test]
fn registration_messages_matches_the_limit() {
    let redirects = RegistrationProblem::InvalidRedirectUri.message();
    let metadata = RegistrationProblem::InvalidMetadata.message();
    assert!(redirects.contains(&format!("1 to {MAX_REDIRECT_URIS} redirect_uris")));
    let name_limit = crate::user::name::MAX_NAME_LENGTH;
    assert!(metadata.contains(&format!("at most {name_limit} characters")));
}
