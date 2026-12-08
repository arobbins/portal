use sqlx::PgExecutor;
use time::OffsetDateTime;

use crate::ids::{ApiTokenId, UserId};

pub struct CountedProblem<'a> {
    pub endpoint: &'a str,
    pub code: &'a str,
    pub field: &'a str,
    pub user_id: UserId,
    pub app_label: Option<&'a str>,
    pub api_token_id: Option<ApiTokenId>,
    pub at: OffsetDateTime,
}

pub async fn query_record_api_problem(
    problem: &CountedProblem<'_>,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO api_problem_counts (endpoint, code, field, user_id, client, count, first_seen_at, last_seen_at)
         VALUES ($1, $2, $3, $4, COALESCE($5, (SELECT public_id FROM api_tokens WHERE id = $6 AND user_id = $4)), 1, $7, $7)
         ON CONFLICT (endpoint, code, field, user_id, client) DO UPDATE SET
             count = api_problem_counts.count + 1,
             first_seen_at = LEAST(api_problem_counts.first_seen_at, EXCLUDED.first_seen_at),
             last_seen_at = GREATEST(api_problem_counts.last_seen_at, EXCLUDED.last_seen_at)",
        problem.endpoint,
        problem.code,
        problem.field,
        problem.user_id.get(),
        problem.app_label,
        problem.api_token_id.map(|id| id.get()),
        problem.at,
    )
    .execute(db)
    .await?;

    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemCountRow {
    pub endpoint: String,
    pub code: String,
    pub field: String,
    pub user_public_id: Option<String>,
    pub email: Option<String>,
    pub client: String,
    pub count: i64,
    pub first_seen_at: OffsetDateTime,
    pub last_seen_at: OffsetDateTime,
}

pub async fn query_list_api_problem_counts(
    db: impl PgExecutor<'_>,
) -> Result<Vec<ProblemCountRow>, sqlx::Error> {
    sqlx::query_as!(
        ProblemCountRow,
        r#"SELECT c.endpoint, c.code, c.field, u.public_id AS "user_public_id?", u.email AS "email?",
            c.client, c.count, c.first_seen_at, c.last_seen_at
        FROM api_problem_counts c
        LEFT JOIN users u ON u.id = c.user_id
        ORDER BY max(c.last_seen_at) OVER (PARTITION BY c.endpoint, c.code, c.field) DESC,
            c.endpoint, c.code, c.field, c.count DESC, c.last_seen_at DESC, c.id"#
    )
    .fetch_all(db)
    .await
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnProblemCount {
    pub endpoint: String,
    pub code: String,
    pub field: String,
    pub client: String,
    pub count: i64,
    pub first_seen_at: OffsetDateTime,
    pub last_seen_at: OffsetDateTime,
}

pub async fn query_list_user_api_problem_counts(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Vec<OwnProblemCount>, sqlx::Error> {
    sqlx::query_as!(
        OwnProblemCount,
        "SELECT endpoint, code, field, client, count, first_seen_at, last_seen_at
        FROM api_problem_counts
        WHERE user_id = $1
        ORDER BY last_seen_at DESC, id",
        user_id.get(),
    )
    .fetch_all(db)
    .await
}

pub async fn query_delete_api_problem(
    endpoint: &str,
    code: &str,
    field: &str,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!(
        "DELETE FROM api_problem_counts WHERE endpoint = $1 AND code = $2 AND field = $3",
        endpoint,
        code,
        field,
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected())
}
