use super::queries::query_list_user_api_problem_counts;
use crate::data_export::{Dataset, utc};
use crate::env::Env;
use crate::user::model::User;

pub async fn api_problems_export(env: &Env<'_>, user: &User) -> Result<Dataset, sqlx::Error> {
    let counts = query_list_user_api_problem_counts(user.id, env.db()).await?;
    Ok(Dataset {
        file: "api_problems.csv",
        about: "Errors your API tokens and connected apps ran into: how often each endpoint returned each error to each client, and when it first and last happened. They're kept until we fix the problem.",
        tables: &["api_problem_counts"],
        columns: &[
            "endpoint",
            "code",
            "field",
            "client",
            "count",
            "first_seen",
            "last_seen",
        ],
        rows: counts
            .into_iter()
            .map(|row| {
                vec![
                    row.endpoint,
                    row.code,
                    row.field,
                    row.client,
                    row.count.to_string(),
                    utc(row.first_seen_at),
                    utc(row.last_seen_at),
                ]
            })
            .collect(),
    })
}
