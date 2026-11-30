use super::actions::terms_records_of;
use crate::data_export::{Dataset, utc};
use crate::env::Env;
use crate::user::model::User;

pub async fn terms_export(env: &Env<'_>, user: &User) -> Result<Dataset, sqlx::Error> {
    let records = terms_records_of(env, user.id).await?;
    Ok(Dataset {
        file: "terms.csv",
        about: "Which versions of the Terms and Privacy policy you agreed to (when you registered) or were shown after they changed.",
        tables: &["terms_records"],
        columns: &["version", "kind", "recorded_at"],
        rows: records
            .into_iter()
            .map(|record| {
                vec![
                    record.version().name(),
                    record.kind.as_str().to_string(),
                    utc(record.recorded_at),
                ]
            })
            .collect(),
    })
}
