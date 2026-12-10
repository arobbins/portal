use topcoat::router::StatusCode;

use crate::action::{ActionProblem, ProblemSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenProblem {
    InvalidRequest,
    InvalidGrant,
    UnsupportedGrantType,
    TooManyRequests,
}

impl ActionProblem for TokenProblem {
    fn spec(self) -> ProblemSpec {
        let bad = StatusCode::BAD_REQUEST;
        match self {
            Self::InvalidRequest => ProblemSpec::new(
                "invalid_request",
                "Send client_id and either code, redirect_uri and code_verifier or refresh_token.",
            )
            .with_status(bad),
            Self::InvalidGrant => ProblemSpec::new(
                "invalid_grant",
                "The code or refresh token is invalid, expired, already used or for another client or resource.",
            )
            .with_status(bad),
            Self::UnsupportedGrantType => ProblemSpec::new(
                "unsupported_grant_type",
                "grant_type must be authorization_code or refresh_token.",
            )
            .with_status(bad),
            Self::TooManyRequests => ProblemSpec::new(
                "too_many_requests",
                "This client is asking for tokens too often. Wait a minute and try again.",
            )
            .with_status(StatusCode::TOO_MANY_REQUESTS),
        }
    }
}
