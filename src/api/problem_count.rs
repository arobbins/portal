use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use serde_json::Value;
use topcoat::router::{StatusCode, content::Json};

use crate::action::{ActionProblem, Caller};
use crate::api::problem::{ApiFailure, ApiResponse};
use crate::env::Env;

pub const UNKNOWN_ENDPOINT: &str = "unknown";
pub const UNKNOWN_TOOL: &str = "unknown_tool";
pub const INVALID_ARGUMENTS: &str = "invalid_arguments";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemSignal {
    pub endpoint: &'static str,
    pub code: String,
    pub field: String,
}

type CountFuture<'a> = Pin<Box<dyn Future<Output = Result<(), sqlx::Error>> + Send + 'a>>;

pub type CountProblem = for<'a> fn(&'a Env<'a>, &'a Caller, &'a ProblemSignal) -> CountFuture<'a>;

static COUNTER: OnceLock<CountProblem> = OnceLock::new();

pub fn register_problem_counter(count: CountProblem) {
    COUNTER.get_or_init(|| count);
}

impl ProblemSignal {
    pub fn new(endpoint: &'static str, code: &str, field: Option<&str>) -> Self {
        Self {
            endpoint,
            code: code.to_string(),
            field: field.unwrap_or_default().to_string(),
        }
    }

    pub fn unknown_tool() -> Self {
        Self::new(UNKNOWN_ENDPOINT, UNKNOWN_TOOL, None)
    }

    pub fn invalid_arguments(endpoint: &'static str) -> Self {
        Self::new(endpoint, INVALID_ARGUMENTS, None)
    }

    pub fn internal_error(endpoint: &'static str) -> Self {
        Self::new(endpoint, ApiFailure::Internal.code(), None)
    }

    pub fn of_response(endpoint: &'static str, response: &ApiResponse) -> Option<Self> {
        let (status, _, Json(body)) = response;
        Self::of_problem(endpoint, *status, body)
    }

    pub fn of_tool_problem(endpoint: &'static str, problem: &Value) -> Option<Self> {
        let status = problem["status"].as_u64()?;
        let status = StatusCode::from_u16(u16::try_from(status).ok()?).ok()?;
        Self::of_problem(endpoint, status, problem)
    }

    fn of_problem(endpoint: &'static str, status: StatusCode, problem: &Value) -> Option<Self> {
        if !is_counted(status) {
            return None;
        }
        let code = problem["code"].as_str()?;
        Some(Self::new(
            endpoint,
            code,
            problem["errors"][0]["field"].as_str(),
        ))
    }
}

fn is_counted(status: StatusCode) -> bool {
    let failed = status.is_client_error() || status.is_server_error();
    let refused = matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS
    );
    failed && !refused
}

pub async fn count_problem(env: &Env<'_>, caller: &Caller, signal: Option<ProblemSignal>) {
    let Some(signal) = signal else {
        return;
    };
    #[cfg(test)]
    crate::server::tools::register();
    let Some(count) = COUNTER.get() else {
        tracing::error!("API problems aren't counted: no counter is registered");
        return;
    };
    if let Err(error) = count(env, caller, &signal).await {
        tracing::error!(
            endpoint = signal.endpoint,
            code = signal.code.as_str(),
            "couldn't count an API problem: {error}"
        );
    }
}

#[cfg(test)]
mod tests;
