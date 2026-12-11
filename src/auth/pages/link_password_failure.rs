use topcoat::{
    context::Cx,
    router::{error::too_many_requests, request},
};

use crate::auth::actions::LinkPasswordProblem;
use crate::web::redisplay;

const RETRY_AFTER_SECS: u64 = 10;

pub(super) struct CodeUsedUpLink;

pub(super) fn link_password_failed(cx: &Cx, problem: LinkPasswordProblem) -> topcoat::Error {
    link_password_failed_with(cx, problem, problem)
}

pub(super) fn link_password_failed_with<F: Send + Sync + 'static>(
    cx: &Cx,
    problem: LinkPasswordProblem,
    failure: F,
) -> topcoat::Error {
    let form_path = request::uri(cx).path();
    match problem {
        LinkPasswordProblem::TooManyAttempts => too_many_requests(RETRY_AFTER_SECS).into(),
        LinkPasswordProblem::ExpiredLink => redisplay(form_path, ()),
        LinkPasswordProblem::WrongCode => redisplay(form_path, CodeUsedUpLink),
        LinkPasswordProblem::Password(_) | LinkPasswordProblem::TooManyCodeAttempts => {
            redisplay(form_path, failure)
        }
    }
}
