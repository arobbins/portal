use schemars::schema_for;
use serde::Serialize;
use serde_json::Value;

use crate::action::ListedProblem;
use crate::api::action::ApiAction;
use crate::api::body::BodyProblem;
use crate::api::catalog::{Endpoint, ErrorDoc, HttpMethod};
use crate::api::problem::ApiFailure;
use crate::permission::TokenAccess;

pub(super) fn has_body(method: HttpMethod) -> bool {
    method != HttpMethod::Get
}

#[expect(clippy::panic, reason = "a wrongly registered action stops startup")]
pub fn endpoint<A: ApiAction>() -> Endpoint {
    let body = has_body(A::METHOD);
    let public = A::PERMISSION.token_access() == TokenAccess::Public;

    Endpoint {
        id: A::ID,
        group: A::GROUP,
        method: A::METHOD,
        path: A::PATH,
        summary: A::SUMMARY,
        description: A::DESCRIPTION,
        public,
        success: A::SUCCESS.as_u16(),
        scope: match A::PERMISSION.token_access() {
            TokenAccess::Scope(scope) => Some(scope),
            TokenAccess::AnyToken | TokenAccess::Public => None,
            TokenAccess::BrowserOnly => panic!("an ApiAction's permission must allow tokens"),
        },
        request: body.then(|| schema_for!(A::Input)),
        response: schema_for!(A::Output),
        example_request: body
            .then(A::example_input)
            .flatten()
            .map(|input| to_value(&input)),
        example_response: to_value(&A::example_output()),
        errors: errors_of::<A>(public, body),
    }
}

fn errors_of<A: ApiAction>(public: bool, body: bool) -> Vec<ErrorDoc> {
    let mut errors = Vec::new();
    if !public {
        errors.push(ErrorDoc::of(ApiFailure::InsufficientScope));
    }
    if body {
        errors.extend(BodyProblem::ALL.into_iter().map(ErrorDoc::of));
    }
    errors.extend(A::Problem::all().iter().copied().map(ErrorDoc::of));
    errors
}

pub(super) fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}
