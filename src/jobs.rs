mod queue;
mod worker;

use std::future::Future;
use std::pin::Pin;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use sqlx::PgExecutor;

use crate::env::App;

const FAILED_JOB_RETENTION: time::Duration = time::Duration::days(30);

pub async fn delete_old_failed_jobs(app: &App) -> Result<u64, sqlx::Error> {
    queue::query_delete_old_failed_jobs(app.clock.now() - FAILED_JOB_RETENTION, &app.db).await
}
pub use worker::Worker;

pub trait Job: Serialize + DeserializeOwned + Send + Sync + 'static {
    const KIND: &'static str;
    const REPEAT_EVERY: Option<time::Duration> = None;
    const MAX_ATTEMPTS: i32 = 5;

    fn run(self, app: &App) -> impl Future<Output = Result<(), JobError>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobError {
    Retry(String),
    Permanent(String),
}

impl JobError {
    pub fn new(error: impl std::fmt::Display) -> Self {
        Self::Retry(error.to_string())
    }

    pub fn permanent(error: impl std::fmt::Display) -> Self {
        Self::Permanent(error.to_string())
    }

    pub fn is_permanent(&self) -> bool {
        matches!(self, Self::Permanent(_))
    }
}

impl std::fmt::Display for JobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Retry(message) | Self::Permanent(message)) = self;
        f.write_str(message)
    }
}

impl From<sqlx::Error> for JobError {
    fn from(error: sqlx::Error) -> Self {
        Self::new(error)
    }
}

impl From<topcoat::Error> for JobError {
    fn from(error: topcoat::Error) -> Self {
        Self::new(error)
    }
}

pub async fn enqueue<J: Job>(job: &J, db: impl PgExecutor<'_>) -> Result<(), sqlx::Error> {
    let payload =
        serde_json::to_value(job).map_err(|error| sqlx::Error::Encode(Box::new(error)))?;
    queue::query_insert_job(J::KIND, &payload, J::MAX_ATTEMPTS, db).await
}

#[cfg(test)]
pub async fn take_queued<J: Job>(db: &sqlx::PgPool) -> Vec<J> {
    let payloads = sqlx::query_scalar!(
        "DELETE FROM jobs WHERE kind = $1 RETURNING payload",
        J::KIND
    )
    .fetch_all(db)
    .await
    .unwrap();
    payloads
        .into_iter()
        .map(|payload| serde_json::from_value(payload).unwrap())
        .collect()
}

type HandlerFuture<'a> = Pin<Box<dyn Future<Output = Result<(), JobError>> + Send + 'a>>;

pub struct Handler {
    kind: &'static str,
    repeat_every: Option<time::Duration>,
    run: for<'a> fn(&'a App, Value) -> HandlerFuture<'a>,
}

impl Handler {
    pub fn of<J: Job>() -> Self {
        Self {
            kind: J::KIND,
            repeat_every: J::REPEAT_EVERY,
            run: run_job::<J>,
        }
    }

    pub async fn run(&self, app: &App, payload: Value) -> Result<(), JobError> {
        (self.run)(app, payload).await
    }
}

fn run_job<J: Job>(app: &App, payload: Value) -> HandlerFuture<'_> {
    Box::pin(async move {
        let job: J = serde_json::from_value(payload)
            .map_err(|e| JobError::permanent(format!("bad `{}` payload: {e}", J::KIND)))?;
        job.run(app).await
    })
}
