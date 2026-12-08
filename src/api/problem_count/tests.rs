use serde_json::json;

use super::*;
use crate::action::{Denied, TooManyAttempts};
use crate::api::body::BodyProblem;
use crate::api::problem::{ApiProblem, denied, or_internal_error};
use crate::api::scope::ApiScope;
use crate::user::name::NameProblem;

const ENDPOINT: &str = "update-profile";
const PRICING: &str = "https://example.test/pricing";

#[test]
fn a_documented_problem_counts_with_its_code_and_field() {
    let response = ApiProblem::of(NameProblem::TooLong).response();

    assert_eq!(
        ProblemSignal::of_response(ENDPOINT, &response),
        Some(ProblemSignal::new(
            ENDPOINT,
            NameProblem::TooLong.code(),
            NameProblem::TooLong.field()
        ))
    );
}

#[test]
fn bad_bodies_count_without_a_field() {
    for problem in BodyProblem::ALL {
        let response = ApiProblem::of(problem).response();

        let signal = ProblemSignal::of_response(ENDPOINT, &response).unwrap();

        assert_eq!(signal.code, problem.code());
        assert_eq!(signal.field, "");
    }
}

#[test]
fn a_server_error_counts_as_internal_error() {
    let response = or_internal_error(Err(topcoat::Error::msg("db-7 refused")));

    assert_eq!(
        ProblemSignal::of_response(ENDPOINT, &response),
        Some(ProblemSignal::internal_error(ENDPOINT))
    );
    assert_eq!(
        ProblemSignal::internal_error(ENDPOINT).code,
        "internal_error"
    );
}

#[test]
fn refusals_rate_limits_and_successes_never_count() {
    let refusals = [
        denied(Denied::MissingScope(ApiScope::ProfileWrite), PRICING),
        denied(Denied::BrowserOnly, PRICING),
        denied(
            Denied::UpgradeRequired(crate::entitlement::Feature::ConnectedApps),
            PRICING,
        ),
        ApiProblem::of(TooManyAttempts).response(),
        crate::api::auth::ApiAuthProblem::InvalidToken.response(),
        crate::api::problem::ok(&json!({ "status": 422, "code": "looks_like_a_problem" })),
    ];

    for response in refusals {
        assert_eq!(ProblemSignal::of_response(ENDPOINT, &response), None);
    }
}

#[test]
fn a_tool_problem_counts_from_its_body_and_a_refused_call_does_not() {
    let (_, _, Json(too_long)) = ApiProblem::of(NameProblem::TooLong).response();
    let (_, _, Json(no_scope)) = denied(Denied::MissingScope(ApiScope::ProfileWrite), PRICING);

    let signal = ProblemSignal::of_tool_problem(ENDPOINT, &too_long).unwrap();

    assert_eq!(signal.code, NameProblem::TooLong.code());
    assert_eq!(signal.field, "name");
    assert_eq!(ProblemSignal::of_tool_problem(ENDPOINT, &no_scope), None);
}

#[test]
fn unknown_tools_share_one_bucket_without_the_name() {
    let signal = ProblemSignal::unknown_tool();

    assert_eq!(signal.endpoint, "unknown");
    assert_eq!(signal.code, "unknown_tool");
    assert_eq!(signal.field, "");
    assert_eq!(
        ProblemSignal::invalid_arguments(ENDPOINT).code,
        "invalid_arguments"
    );
}
