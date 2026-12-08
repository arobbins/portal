use std::future::Future;
use std::pin::Pin;

use super::queries::{CountedProblem, query_record_api_problem};
use crate::action::{Caller, Channel};
use crate::api::problem_count::ProblemSignal;
use crate::env::Env;

type CountFuture<'a> = Pin<Box<dyn Future<Output = Result<(), sqlx::Error>> + Send + 'a>>;

pub fn count_api_problem<'a>(
    env: &'a Env<'a>,
    caller: &'a Caller,
    signal: &'a ProblemSignal,
) -> CountFuture<'a> {
    Box::pin(record(env, caller, signal))
}

async fn record(env: &Env<'_>, caller: &Caller, signal: &ProblemSignal) -> Result<(), sqlx::Error> {
    let (app_label, api_token_id) = match &caller.via {
        Channel::Browser => return Ok(()),
        Channel::App(app) => (Some(app.label.as_str()), None),
        Channel::ApiToken { id, .. } => (None, Some(*id)),
    };
    let problem = CountedProblem {
        endpoint: signal.endpoint,
        code: &signal.code,
        field: &signal.field,
        user_id: caller.user.id,
        app_label,
        api_token_id,
        at: env.now(),
    };
    query_record_api_problem(&problem, env.db()).await
}
