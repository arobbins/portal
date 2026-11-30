use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};

use super::record::{TermsRecord, TermsRecordKind};
use crate::ids::UserId;

pub struct NewTermsRecord {
    pub user_id: UserId,
    pub version: Date,
    pub kind: TermsRecordKind,
    pub recorded_at: OffsetDateTime,
}

pub async fn query_insert_terms_record(
    record: &NewTermsRecord,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "INSERT INTO terms_records (user_id, version, kind, recorded_at) VALUES ($1, $2, $3, $4) ON CONFLICT (user_id, version) DO NOTHING",
        record.user_id.get(),
        record.version,
        record.kind.as_str(),
        record.recorded_at,
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn query_get_terms_record_for_version(
    user_id: UserId,
    version: Date,
    db: impl PgExecutor<'_>,
) -> Result<Option<TermsRecord>, sqlx::Error> {
    sqlx::query_as!(
        TermsRecord,
        r#"SELECT version, kind AS "kind: TermsRecordKind", recorded_at FROM terms_records WHERE user_id = $1 AND version = $2"#,
        user_id.get(),
        version,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_list_terms_records(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Vec<TermsRecord>, sqlx::Error> {
    sqlx::query_as!(
        TermsRecord,
        r#"SELECT version, kind AS "kind: TermsRecordKind", recorded_at FROM terms_records WHERE user_id = $1 ORDER BY version DESC"#,
        user_id.get(),
    )
    .fetch_all(db)
    .await
}

pub async fn query_delete_terms_records(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Vec<TermsRecord>, sqlx::Error> {
    sqlx::query_as!(
        TermsRecord,
        r#"DELETE FROM terms_records WHERE user_id = $1 RETURNING version, kind AS "kind: TermsRecordKind", recorded_at"#,
        user_id.get(),
    )
    .fetch_all(db)
    .await
}
